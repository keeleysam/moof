package foundation

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"testing"
	"time"
	"unicode/utf8"
)

func TestCyclicValuesAreAnError(t *testing.T) {
	e := testEngine(t)
	m := map[string]any{}
	m["self"] = m
	l := []any{nil}
	l[0] = l
	type pointer *pointer
	var self pointer
	self = &self
	typed := map[string][]any{"l": l}
	for name, v := range map[string]any{"map": m, "slice": l, "pointer": self, "typed map": typed} {
		if _, err := e.EvaluatePredicate(context.Background(), "TRUEPREDICATE", PredicateOptions{Object: v}); err == nil || !strings.Contains(err.Error(), "nested more than 1000 levels") {
			t.Errorf("%s: got %v", name, err)
		}
	}
	// 1000 levels below the top encode, one more doesn't, as in the Java and Python bindings
	var deep any = 1
	for i := 0; i < 1000; i++ {
		deep = []any{deep}
	}
	var b strings.Builder
	if err := encode(&b, deep); err != nil {
		t.Fatalf("1000 levels: %v", err)
	}
	b.Reset()
	if err := encode(&b, []any{deep}); err == nil {
		t.Fatal("1001 levels: want an error")
	}
}

// slowMatch is a MATCHES that is given up after some seconds.
func slowMatch() (string, PredicateOptions) {
	return "%@ MATCHES %@", PredicateOptions{Arguments: []any{strings.Repeat("a", 2000), "((a{1,100}){1,100}){1,100}b"}}
}

func TestContextDeadlineStopsACall(t *testing.T) {
	e := testEngine(t)
	ctx, cancel := context.WithTimeout(context.Background(), 200*time.Millisecond)
	defer cancel()
	format, opts := slowMatch()
	start := time.Now()
	_, err := e.EvaluatePredicate(ctx, format, opts)
	if !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("want context.DeadlineExceeded, got %v", err)
	}
	if d := time.Since(start); d > 5*time.Second {
		t.Fatalf("the call took %v after its deadline of 200ms", d)
	}
	// the stopped instance was replaced, so the engine still answers
	r := mustEval(t, e, "a == 1", PredicateOptions{Object: map[string]any{"a": 1}})
	if r.Error != nil || !r.Value {
		t.Fatalf("after the deadline: %+v", r)
	}
}

func TestCancelledContextIsNotCalled(t *testing.T) {
	e := testEngine(t)
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if _, err := e.EvaluatePredicate(ctx, "TRUEPREDICATE", PredicateOptions{}); !errors.Is(err, context.Canceled) {
		t.Fatalf("want context.Canceled, got %v", err)
	}
	if _, err := e.Releases(ctx); !errors.Is(err, context.Canceled) {
		t.Fatalf("releases: want context.Canceled, got %v", err)
	}
}

func TestContextDeadlineWhileWaitingForTheEngine(t *testing.T) {
	e, err := NewEngine(context.Background(), WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(context.Background())
	format, opts := slowMatch()
	slow, cancelSlow := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancelSlow()
	done := make(chan error, 1)
	go func() {
		_, err := e.EvaluatePredicate(slow, format, opts)
		done <- err
	}()
	// wait until the slow call holds the engine
	for deadline := time.Now().Add(5 * time.Second); len(e.pool.Slots) == 0; time.Sleep(time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatal("the slow call never started")
		}
	}
	// this call waits behind the slow one, and gives up when its own deadline passes
	ctx, cancel := context.WithTimeout(context.Background(), 200*time.Millisecond)
	defer cancel()
	start := time.Now()
	if _, err := e.EvaluatePredicate(ctx, "TRUEPREDICATE", PredicateOptions{}); !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("want context.DeadlineExceeded, got %v", err)
	}
	if d := time.Since(start); d > 2*time.Second {
		t.Fatalf("waited %v for a deadline of 200ms", d)
	}
	cancelSlow()
	<-done
}

func TestInjectedNow(t *testing.T) {
	e := testEngine(t)
	now := time.Date(2001, 1, 1, 0, 0, 0, 500, time.UTC)
	if r := mustEval(t, e, "now() == %@", PredicateOptions{Arguments: []any{now}, Now: now}); r.Error != nil || !r.Value {
		t.Fatalf("got %+v", r)
	}
	if r := mustEval(t, e, "now() == %@", PredicateOptions{Arguments: []any{now}, Now: now.Add(time.Nanosecond)}); r.Error != nil || r.Value {
		t.Fatalf("a nanosecond later: %+v", r)
	}
}

func TestTenMegabyteFormat(t *testing.T) {
	e := testEngine(t)
	pad := strings.Repeat(" ", 5<<20)
	r := mustEval(t, e, pad+"TRUEPREDICATE"+pad, PredicateOptions{})
	if r.Error != nil || !r.Value {
		t.Fatalf("got %+v", r.Error)
	}
}

func TestEmptyReleaseIsTheDefault(t *testing.T) {
	e := testEngine(t)
	r := mustEval(t, e, "1 == 1", PredicateOptions{Release: ""})
	if r.Error != nil || !r.Value || r.Release != "27.2.1-26B131" {
		t.Fatalf("got %+v", r)
	}
}

// lateContext is done from the second time it is asked, as a context that ends while a call waits for an instance is. Its Done channel is never closed.
type lateContext struct {
	context.Context
	asked int
}

func (c *lateContext) Err() error {
	if c.asked++; c.asked > 1 {
		return context.Canceled
	}
	return nil
}

func TestAContextThatEndsWhileWaitingLosesNoInstance(t *testing.T) {
	e := testEngine(t)
	warm := e.pool.Idle[0]
	if _, err := e.ReleasesJSON(&lateContext{Context: context.Background()}); !errors.Is(err, context.Canceled) {
		t.Errorf("got %v", err)
	}
	if len(e.pool.Idle) != 1 || e.pool.Idle[0] != warm || len(e.pool.Slots) != 0 {
		t.Errorf("%d idle instances and %d calls, want the warm one and none", len(e.pool.Idle), len(e.pool.Slots))
	}
}

func TestErrorTextFromUntrustedBytesIsCut(t *testing.T) {
	long := strings.Repeat("é", 1<<20)
	e := testEngine(t)
	check := func(what string, err error) {
		t.Helper()
		switch {
		case err == nil:
			t.Errorf("%s: want an error", what)
		case len(err.Error()) > 2000:
			t.Errorf("%s: the message is %d bytes", what, len(err.Error()))
		case !utf8.ValidString(err.Error()):
			t.Errorf("%s: the message is not UTF-8", what)
		}
	}
	for what, object := range map[string]any{
		"a number":         json.Number(long),
		"a huge number":    json.Number(strings.Repeat("9", 1<<20)),
		"a key on the way": map[string]any{long: make(chan int)},
		"keys on the way":  json.RawMessage(`{"` + long + `":{"` + long + `":1e999}}`),
	} {
		_, err := e.EvaluatePredicate(context.Background(), "TRUEPREDICATE", PredicateOptions{Object: object})
		check(what, err)
	}
	key := strings.Repeat("0", 64)
	encoding := func(release, key, arguments string) []byte {
		return []byte(`{"version":1,"release":` + release + `,"derived":{"canonical":{"format":"a == %@","arguments":` + arguments + `},"key":"` + key + `","tree_key":"` + key + `","id":"` + key + `"}}`)
	}
	for what, data := range map[string][]byte{
		"a key":              encoding(`"r"`, long, `[]`),
		"arguments":          encoding(`"r"`, key, `"`+long+`"`),
		"a kind of argument": encoding(`"r"`, key, `[{"`+long+`":1}]`),
		"an argument":        encoding(`"r"`, key, `[{"a":"`+long+`","b":1}]`),
		"a kind of value":    encoding(`"r"`, key, `[{"value":{"`+long+`":"1"}}]`),
		"a real":             encoding(`"r"`, key, `[{"value":{"real":"`+long+`"}}]`),
		"a date":             encoding(`"r"`, key, `[{"value":{"date":"`+long+`"}}]`),
		"a version":          []byte(`{"version":` + strings.Repeat("9", 1<<20) + `}`),
	} {
		check(what, new(NSPredicate).UnmarshalBinary(data))
	}
}

func TestAnEmptyBatchOnAClosedEngine(t *testing.T) {
	ctx := context.Background()
	p := mustCompile(t, sharedEngine(t), "a == 1")
	e := closedEngine(t)
	if rs, err := e.EvaluateMany(ctx, p, nil, EvalOptions{}); rs != nil || !errors.Is(err, ErrEngineClosed) {
		t.Errorf("EvaluateMany: %v, %v", rs, err)
	}
	if rs, err := e.EvaluateAll(ctx, nil, nil, EvalOptions{}); rs != nil || !errors.Is(err, ErrEngineClosed) {
		t.Errorf("EvaluateAll: %v, %v", rs, err)
	}
	open := sharedEngine(t)
	if rs, err := open.EvaluateMany(ctx, p, nil, EvalOptions{}); rs == nil || len(rs) != 0 || err != nil {
		t.Errorf("EvaluateMany on an open engine: %v, %v", rs, err)
	}
}

func TestARequestTooLargeForTheModuleTakesNoInstance(t *testing.T) {
	ctx := context.Background()
	e, err := newEngine(ctx, 40, WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	// With the only instance taken, a call that waited for one would end with its context instead.
	held, err := e.pool.Acquire(ctx, caller)
	if err != nil {
		t.Fatal(err)
	}
	defer e.pool.Release(held)
	short, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	_, err = e.EvaluatePredicateJSON(short, make([]byte, 40<<16))
	if !errors.Is(err, ErrRequestTooLarge) || errors.Is(err, ErrTrapped) {
		t.Errorf("got %v", err)
	}
}

// Integers and reals divide differently, so the answer shows which of the two a json.Number was read as.
func TestAJSONNumberKeepsItsKind(t *testing.T) {
	ctx := context.Background()
	e := sharedEngine(t)
	p := mustCompile(t, e, "x / 2 == 3")
	for number, want := range map[json.Number]bool{"7": true, "7.0": false} {
		got, err := e.EvaluateWithObject(ctx, p, map[string]any{"x": number}, EvalOptions{})
		wantAnswer(t, want, got, err)
	}
}
