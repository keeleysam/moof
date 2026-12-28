package foundation

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"reflect"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"
)

// theEngine is for the tests that don't mind what other tests did with it, since making one takes most of a test's time.
var theEngine = sync.OnceValues(func() (*Engine, error) { return NewEngine(context.Background()) })

func sharedEngine(t *testing.T) *Engine {
	t.Helper()
	e, err := theEngine()
	if err != nil {
		t.Fatal(err)
	}
	return e
}

func closedEngine(t *testing.T) *Engine {
	t.Helper()
	e := testEngine(t)
	if err := e.Close(context.Background()); err != nil {
		t.Fatal(err)
	}
	return e
}

func mustCompile(t *testing.T, e *Engine, format string, args ...any) *NSPredicate {
	t.Helper()
	p, err := e.PredicateWithFormat(context.Background(), format, args)
	if err != nil {
		t.Fatalf("%s: %v", format, err)
	}
	return p
}

// wantAnswer checks one evaluation, given its outcome.
func wantAnswer(t *testing.T, want, got bool, err error) {
	t.Helper()
	if err != nil || got != want {
		t.Fatalf("got %v, %v, want %v", got, err, want)
	}
}

// remembered says whether the instance that answers the next call knows the predicate by its id.
func remembered(t *testing.T, e *Engine, p *NSPredicate) bool {
	t.Helper()
	out, err := e.CallJSON(context.Background(), "evaluate", []byte(`{"compiled":{"id":"`+p.state.Load().derived.ID+`"},"now":"2026-12-20T00:00:00Z"}`))
	if err != nil {
		t.Fatal(err)
	}
	var r evalResponse
	if err := json.Unmarshal(out, &r); err != nil {
		t.Fatal(err)
	}
	return !missed(r.Error)
}

func TestCompileAndEvaluate(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	date := time.Date(2001, 1, 1, 0, 0, 0, 500, time.UTC)
	p := mustCompile(t, e, "%K == %@ AND $v == 2 AND now() == %@", KeyPath("a"), 4, date)
	opts := EvalOptions{Variables: map[string]any{"v": 2}, Now: date}
	got, err := e.EvaluateWithObject(ctx, p, map[string]any{"a": 4}, opts)
	wantAnswer(t, true, got, err)
	got, err = e.EvaluateWithObject(ctx, p, map[string]any{"a": 5}, opts)
	wantAnswer(t, false, got, err)
	if p.Release() != "27.2.1-26B131" || len(p.Warnings()) != 0 {
		t.Errorf("release %q, warnings %v", p.Release(), p.Warnings())
	}

	got, err = e.EvaluateWithObject(ctx, mustCompile(t, e, "now() > %@", date), nil, EvalOptions{})
	wantAnswer(t, true, got, err)

	// an evaluation error is an error of EvaluateWithObject and part of the result of EvaluateDetailed, as with Engine.EvaluatePredicate
	raises := mustCompile(t, e, "$missing == 1")
	var perr *Error
	if _, err := e.EvaluateWithObject(ctx, raises, nil, EvalOptions{}); !errors.Is(err, ErrVariableNotBound) || !errors.As(err, &perr) || perr.Phase != "evaluate" {
		t.Errorf("got %v", err)
	}
	r, err := e.EvaluateDetailed(ctx, raises, nil, EvalOptions{})
	if err != nil || !errors.Is(r.Error, ErrVariableNotBound) || r.Release != p.Release() {
		t.Errorf("got %+v, %v", r, err)
	}
}

func TestCompileForRelease(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p, err := e.PredicateWithFormat(ctx, "1 == 1", nil, ForRelease("15.5"))
	if err != nil {
		t.Fatal(err)
	}
	if ws := p.Warnings(); len(ws) != 1 || ws[0].Code != CodeReleaseNotRecorded {
		t.Fatalf("warnings = %v", ws)
	}
	p.Warnings()[0].Code = "changed"
	if p.Warnings()[0].Code != CodeReleaseNotRecorded {
		t.Error("Warnings gives out the predicate's own slice")
	}
	r, err := e.EvaluateDetailed(ctx, p, nil, EvalOptions{})
	if err != nil || !r.Value || !reflect.DeepEqual(r.Warnings, p.Warnings()) || r.Release != p.Release() {
		t.Errorf("got %+v, %v", r, err)
	}

	_, err = e.PredicateWithFormat(ctx, "uppercase(a) == 'A'", nil, ForRelease("10.4.11"))
	var perr *Error
	if !errors.As(fmt.Errorf("wrapped: %w", err), &perr) || !errors.Is(err, ErrReleaseDoesntParse) || perr.Phase != "parse" || perr.Position != nil {
		t.Errorf("got %v", err)
	}
	if _, err := e.PredicateWithFormat(ctx, `"😀" ==`, nil); !errors.As(err, &perr) || perr.Position == nil || *perr.Position != 6 {
		t.Errorf("got %v", err)
	}
	if _, err := e.PredicateWithFormat(ctx, "1 == 1", nil, ForRelease("nonsense")); !errors.Is(err, ErrReleaseInvalid) {
		t.Errorf("got %v", err)
	}
}

func TestZeroPredicate(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	good := mustCompile(t, e, "a == 1")
	for name, p := range map[string]*NSPredicate{"zero": {}, "nil": nil} {
		t.Run(name, func(t *testing.T) {
			errs := map[string]error{}
			_, errs["EvaluateWithObject"] = e.EvaluateWithObject(ctx, p, nil, EvalOptions{})
			_, errs["EvaluateDetailed"] = e.EvaluateDetailed(ctx, p, nil, EvalOptions{})
			_, errs["EvaluateMany"] = e.EvaluateMany(ctx, p, []any{1}, EvalOptions{})
			_, errs["WithRelease"] = e.WithRelease(ctx, p, "")
			_, errs["PredicateWithSubstitutionVariables"] = e.PredicateWithSubstitutionVariables(ctx, p, nil)
			_, errs["IsEqual"] = p.IsEqual(good)
			_, errs["IsEqual of it"] = good.IsEqual(p)
			_, errs["MarshalJSON"] = p.MarshalJSON()
			_, errs["MarshalBinary"] = p.MarshalBinary()
			_, errs["EvaluateAll"] = e.EvaluateAll(ctx, []*NSPredicate{good, p}, nil, EvalOptions{})
			for call, err := range errs {
				if !errors.Is(err, ErrZeroPredicate) {
					t.Errorf("%s: got %v", call, err)
				}
			}
			if !strings.Contains(errs["EvaluateAll"].Error(), "predicates[1]") {
				t.Errorf("EvaluateAll doesn't say which: %v", errs["EvaluateAll"])
			}
			format, args := p.CanonicalFormat()
			if p.Release() != "" || p.Warnings() != nil || format != "" || args != nil || p.Hash() != 0 || p.String() == "" {
				t.Error("a method of no predicate gives a value")
			}
			if p.Equal(good) || good.Equal(p) || p.SameTree(good) || good.SameTree(p) || !p.Equal(nil) || !p.SameTree(&NSPredicate{}) {
				t.Error("no predicate equals only no predicate")
			}
		})
	}
	var none *NSPredicate
	if err := none.UnmarshalJSON([]byte("{}")); !errors.Is(err, ErrZeroPredicate) {
		t.Errorf("UnmarshalJSON into nil: %v", err)
	}
	if err := none.UnmarshalBinary([]byte("{}")); !errors.Is(err, ErrZeroPredicate) {
		t.Errorf("UnmarshalBinary into nil: %v", err)
	}
}

func TestMarshalRoundTrip(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	original, err := e.PredicateWithFormat(ctx, "a < 3 AND b == %@ AND c != '<&>\u2028é'", []any{time.Date(2001, 1, 1, 0, 0, 0, 0, time.UTC)}, ForRelease("15.5"))
	if err != nil {
		t.Fatal(err)
	}
	object := map[string]any{"a": 1, "b": time.Date(2001, 1, 1, 0, 0, 0, 0, time.UTC), "c": "x"}
	type config struct {
		Filter *NSPredicate
		Unset  *NSPredicate
	}
	through := map[string]func() (*NSPredicate, error){
		"json": func() (*NSPredicate, error) {
			data, err := json.Marshal(config{Filter: original})
			if err != nil {
				return nil, err
			}
			var c config
			err = json.Unmarshal(data, &c)
			if c.Unset != nil {
				t.Error("null made a predicate")
			}
			return c.Filter, err
		},
		"indented json": func() (*NSPredicate, error) {
			data, err := json.MarshalIndent(original, "", "  ")
			if err != nil {
				return nil, err
			}
			p := new(NSPredicate)
			return p, json.Unmarshal(data, p)
		},
		"binary": func() (*NSPredicate, error) {
			data, err := original.MarshalBinary()
			if err != nil {
				return nil, err
			}
			p := new(NSPredicate)
			err = p.UnmarshalBinary(data)
			clear(data) // the predicate must not keep the caller's bytes
			return p, err
		},
	}
	for name, load := range through {
		t.Run(name, func(t *testing.T) {
			p, err := load()
			if err != nil {
				t.Fatal(err)
			}
			check := func(when string) {
				t.Helper()
				format, args := p.CanonicalFormat()
				wantFormat, wantArgs := original.CanonicalFormat()
				equal, err := p.IsEqual(original)
				if !p.Equal(original) || !original.SameTree(p) || !equal || err != nil || p.Hash() != original.Hash() || p.String() != original.String() || p.Release() != original.Release() || format != wantFormat || !reflect.DeepEqual(args, wantArgs) {
					t.Errorf("%s: %v differs from %v", when, p, original)
				}
			}
			// before String and a call have decoded it, it has none
			if p.Warnings() != nil {
				t.Errorf("warnings before a call: %v", p.Warnings())
			}
			check("before a call")
			got, err := e.EvaluateWithObject(ctx, p, object, EvalOptions{})
			wantAnswer(t, true, got, err)
			check("after a call")
			if !reflect.DeepEqual(p.Warnings(), original.Warnings()) {
				t.Errorf("warnings after a call: %v, want %v", p.Warnings(), original.Warnings())
			}
			first, _ := original.MarshalBinary()
			second, _ := p.MarshalBinary()
			if !bytes.Equal(first, second) {
				t.Errorf("the encoding changed from %s to %s", first, second)
			}
		})
	}
	p := new(NSPredicate)
	if err := json.Unmarshal([]byte("null"), p); err != nil || p.Release() != "" {
		t.Errorf("null: %v, %v", p, err)
	}
}

// tampered is an encoding with one text in it replaced.
func tampered(t *testing.T, p *NSPredicate, old, new string) []byte {
	t.Helper()
	data, err := p.MarshalJSON()
	if err != nil {
		t.Fatal(err)
	}
	out := strings.Replace(string(data), old, new, 1)
	if out == string(data) {
		t.Fatalf("%s isn't in %s", old, data)
	}
	return []byte(out)
}

func TestUnmarshalChecksWhatItCan(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	p := mustCompile(t, e, "a == %@", []byte("x"))
	key := p.state.Load().derived.Key
	for name, data := range map[string][]byte{
		"empty":             nil,
		"not JSON":          []byte("{"),
		"another type":      []byte(`"a == 1"`),
		"an empty object":   []byte(`{}`),
		"no version":        tampered(t, p, `"version":1,`, ``),
		"version 0":         tampered(t, p, `"version":1,`, `"version":0,`),
		"a half version":    tampered(t, p, `"version":1,`, `"version":1.5,`),
		"no release":        tampered(t, p, `"release":"27.2.1-26B131",`, ``),
		"no derived":        tampered(t, p, `"derived":`, `"other":`),
		"no canonical":      tampered(t, p, `"canonical":`, `"other":`),
		"a short key":       tampered(t, p, key, key[1:]),
		"a key of not hex":  tampered(t, p, key, "x"+key[1:]),
		"an argument kind":  tampered(t, p, `[{"value":{"data":"eA=="}}]},"key"`, `[{"other":1}]},"key"`),
		"an argument value": tampered(t, p, `[{"value":{"data":"eA=="}}]},"key"`, `[{"value":{"data":"!"}}]},"key"`),
		"not UTF-8":         tampered(t, p, `a == `, "\xff == "),
	} {
		q := new(NSPredicate)
		if err := q.UnmarshalJSON(data); err == nil {
			t.Errorf("%s: UnmarshalJSON takes %s", name, data)
		}
		if err := q.UnmarshalBinary(data); err == nil || q.Release() != "" {
			t.Errorf("%s: UnmarshalBinary takes %s", name, data)
		}
	}
}

// A later version of the layout needn't have the members that the methods need.
func TestUnmarshalOfALaterVersionSaysSo(t *testing.T) {
	t.Parallel()
	p := mustCompile(t, sharedEngine(t), "a == 1")
	for _, data := range [][]byte{
		[]byte(`{"version":2}`),
		[]byte(`{"version":2,"release":{"name":"28"},"derived":[]}`),
		tampered(t, p, `"version":1`, `"version":18446744073709551615`),
	} {
		q := new(NSPredicate)
		for name, err := range map[string]error{"UnmarshalBinary": q.UnmarshalBinary(data), "json.Unmarshal": json.Unmarshal(data, q)} {
			var perr *Error
			if !errors.As(err, &perr) || !errors.Is(err, ErrCompiledTooNew) || perr.Phase != "request" || !strings.Contains(perr.Message, "and this library reads up to 1") {
				t.Errorf("%s of %s: got %v", name, data, err)
			}
		}
		if q.Release() != "" {
			t.Errorf("%s was loaded", data)
		}
	}
	// the core gives the same message
	out, err := sharedEngine(t).CallJSON(context.Background(), "decode", []byte(`{"compiled":{"version":2}}`))
	err2 := new(NSPredicate).UnmarshalBinary([]byte(`{"version":2}`))
	var perr *Error
	if err != nil || !errors.As(err2, &perr) || !strings.Contains(string(out), `"message":"`+perr.Message+`"`) {
		t.Errorf("the core gives %s, %v, and unmarshalling %v", out, err, err2)
	}
}

func TestAForgedPredicateIsAPredicateError(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	closed := closedEngine(t)
	ctx := context.Background()
	p := mustCompile(t, e, "a == 1")
	for name, c := range map[string]struct {
		data []byte
		want error
	}{
		"another source": {tampered(t, p, `"format":"a == 1"`, `"format":"a == 2"`), ErrCompiledSourceMismatch},
		"new rules":      {tampered(t, p, `"rules":1`, `"rules":2`), ErrCompiledTooNew},
		"a new release":  {tampered(t, p, `"release":"27.2.1-26B131"`, `"release":"99.1-45A123"`), ErrCompiledTooNew},
		"an extra field": {tampered(t, p, `"version":1`, `"version":1,"extra":1`), ErrCompiledInvalid},
	} {
		t.Run(name, func(t *testing.T) {
			forged := new(NSPredicate)
			if err := json.Unmarshal(c.data, forged); err != nil {
				t.Fatal(err)
			}
			if _, err := e.EvaluateWithObject(ctx, forged, nil, EvalOptions{}); !errors.Is(err, c.want) {
				t.Fatalf("got %v, want %v", err, c.want)
			}
			// the error is remembered, so even a closed engine isn't asked again
			r, err := closed.EvaluateDetailed(ctx, forged, nil, EvalOptions{})
			if err != nil || !errors.Is(r.Error, c.want) {
				t.Errorf("EvaluateDetailed: %+v, %v", r, err)
			}
			if _, err := closed.EvaluateMany(ctx, forged, []any{1}, EvalOptions{}); !errors.Is(err, c.want) {
				t.Errorf("EvaluateMany: %v", err)
			}
			if _, err := closed.WithRelease(ctx, forged, ""); !errors.Is(err, c.want) {
				t.Errorf("WithRelease: %v", err)
			}
			rs, err := e.EvaluateAll(ctx, []*NSPredicate{p, forged, p}, map[string]any{"a": 1}, EvalOptions{})
			if err != nil || len(rs) != 3 || !rs[0].Value || !errors.Is(rs[1].Error, c.want) || !rs[2].Value {
				t.Errorf("EvaluateAll: %+v, %v", rs, err)
			}
			if forged.Release() == "" {
				t.Error("the carried release is gone")
			}
		})
	}
}

// reloaded is the predicate through its encoding, so that it isn't decoded yet.
func reloaded(t *testing.T, p *NSPredicate) *NSPredicate {
	t.Helper()
	data, err := p.MarshalBinary()
	if err != nil {
		t.Fatal(err)
	}
	q := new(NSPredicate)
	if err := q.UnmarshalBinary(data); err != nil {
		t.Fatal(err)
	}
	return q
}

func TestDecodingDoesNotRememberAnEngineFailure(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := reloaded(t, mustCompile(t, e, "a == 1"))

	cancelled, cancel := context.WithCancel(ctx)
	cancel()
	if _, err := e.EvaluateWithObject(cancelled, p, nil, EvalOptions{}); !errors.Is(err, context.Canceled) {
		t.Fatalf("got %v", err)
	}
	if _, err := closedEngine(t).EvaluateWithObject(ctx, p, nil, EvalOptions{}); !errors.Is(err, ErrEngineClosed) {
		t.Fatalf("got %v", err)
	}
	got, err := e.EvaluateWithObject(ctx, p, map[string]any{"a": 1}, EvalOptions{})
	wantAnswer(t, true, got, err)
}

func TestDecodingDoesNotHoldUpOthersPastTheirDeadline(t *testing.T) {
	t.Parallel()
	e, err := NewEngine(context.Background(), WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(context.Background())
	p := reloaded(t, mustCompile(t, e, "a == 1"))
	// the only instance is busy, so the first call waits for it with the predicate locked
	in, err := e.pool.Acquire(context.Background(), caller)
	if err != nil {
		t.Fatal(err)
	}
	first := make(chan error, 1)
	go func() {
		_, err := e.EvaluateWithObject(context.Background(), p, nil, EvalOptions{})
		first <- err
	}()
	for len(p.state.Load().decoding) == 0 {
		time.Sleep(time.Millisecond)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	start := time.Now()
	if _, err := e.EvaluateWithObject(ctx, p, nil, EvalOptions{}); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("got %v", err)
	}
	if d := time.Since(start); d > 2*time.Second {
		t.Errorf("waited %v for a deadline of 50ms", d)
	}
	if p.Release() == "" {
		t.Error("the carried fields can't be read meanwhile")
	}
	e.pool.Release(in)
	if err := <-first; err != nil {
		t.Errorf("the first call: %v", err)
	}
}

func TestCanonicalFormat(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	date := time.Date(2001, 1, 1, 0, 0, 0, 5, time.UTC)
	args := []any{KeyPath("a b"), date, []byte{1, 2}, math.Inf(1), int64(math.MinInt64), map[string]any{"k": []any{1.5, int64(2), "s", nil, true, map[string]any{}}}}
	p := mustCompile(t, e, "%K == %@ AND a == %@ AND a == %@ AND a == %@ AND a == %@ AND b == 'x'", args...)
	format, got := p.CanonicalFormat()
	if format != `%K == %@ AND a == %@ AND a == %@ AND a == %@ AND a == %@ AND b == "x"` || !reflect.DeepEqual(got, args) {
		t.Fatalf("got %s, %#v", format, got)
	}
	got[2].([]byte)[0] = 9
	if _, again := p.CanonicalFormat(); !reflect.DeepEqual(again, args) {
		t.Error("CanonicalFormat gives out the predicate's own values")
	}
	q, err := e.PredicateFromCanonical(ctx, format, args, ForRelease(p.Release()))
	if err != nil || !q.SameTree(p) {
		t.Errorf("CompileCanonical: %v, %v", q, err)
	}

	if s := mustCompile(t, e, "( a==1 )").String(); s != "a == 1" {
		t.Errorf("String() = %s", s)
	}
	for format, want := range map[string]string{"size == 10": "SIZE == 10", "%K == 1": "a b == 1"} {
		var args []any
		if strings.HasPrefix(format, "%K") {
			args = []any{KeyPath("a b")}
		}
		p := mustCompile(t, e, format, args...)
		if s := fmt.Sprint(p); s != want || s != p.PredicateFormat() {
			t.Errorf("%s: String() = %s", format, s)
		}
	}
	if s := mustCompile(t, e, "d == %@", date).String(); s != `d == CAST(0.000000, "NSDate")` {
		t.Errorf("String() = %s", s)
	}
	odd := compare(key("a"), 77, constant(t, 1))
	if s := odd.String(); !strings.HasPrefix(s, "<no predicate: ") || !strings.Contains(s, string(CodeOperatorTypeUnknown)) {
		t.Errorf("String() = %s", s)
	}
}

func TestEquality(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	compile := func(format, release string, args ...any) *NSPredicate {
		p, err := e.PredicateWithFormat(ctx, format, args, ForRelease(release))
		if err != nil {
			t.Fatal(err)
		}
		return p
	}
	base := compile("a == 1", "")
	for _, c := range []struct {
		name                 string
		p                    *NSPredicate
		equal, tree, isEqual bool
	}{
		{"itself", base, true, true, true},
		{"the same", compile("a == 1", ""), true, true, true},
		{"another format", compile("a  ==  1", ""), false, true, true},
		{"another release", compile("a == 1", "10.15"), false, true, true},
		{"a real", compile("a == 1.0", ""), false, false, true},
		{"another number", compile("a == 2", ""), false, false, false},
	} {
		isEqual, err := base.IsEqual(c.p)
		if err != nil || base.Equal(c.p) != c.equal || base.SameTree(c.p) != c.tree || isEqual != c.isEqual {
			t.Errorf("%s: Equal %v, SameTree %v, IsEqual %v, %v", c.name, base.Equal(c.p), base.SameTree(c.p), isEqual, err)
		}
		if (base.Hash() == c.p.Hash()) != c.equal {
			t.Errorf("%s: hashes %x and %x", c.name, base.Hash(), c.p.Hash())
		}
	}
	if want := base.state.Load().derived.Key[:16]; fmt.Sprintf("%016x", base.Hash()) != want {
		t.Errorf("Hash() = %x, want %s", base.Hash(), want)
	}

	nan := compile("a == %@", "", math.NaN())
	for other, want := range map[*NSPredicate]bool{nan: true, base: false} {
		if equal, err := nan.IsEqual(other); err != nil || equal != want {
			t.Errorf("IsEqual with a NaN gives %v, %v, want %v", equal, err, want)
		}
	}
}

// As on a Mac, a real past 2^53 is equal to both of two integers that aren't equal to each other.
func TestIsEqualPast2ToThe53(t *testing.T) {
	var p [3]*NSPredicate
	for i, format := range []string{"a == 9007199254740992", "a == 9007199254740993", "a == 9007199254740992.0"} {
		made, err := PredicateWithFormat(format)
		if err != nil {
			t.Fatal(err)
		}
		p[i] = made
	}
	for _, c := range []struct {
		a, b int
		want bool
	}{{0, 2, true}, {2, 1, true}, {1, 1, true}, {0, 1, false}} {
		if equal, err := p[c.a].IsEqual(p[c.b]); err != nil || equal != c.want {
			t.Errorf("%v and %v: %v, %v, want %v", p[c.a], p[c.b], equal, err, c.want)
		}
	}
}

func TestWithReleaseAndVariables(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := mustCompile(t, e, "a == $x AND b == $y")
	some, err := e.PredicateWithSubstitutionVariables(ctx, p, map[string]any{"x": 1})
	if err != nil {
		t.Fatal(err)
	}
	if ws := some.Warnings(); len(ws) != 0 {
		t.Errorf("warnings = %v", ws)
	}
	moved, err := e.WithRelease(ctx, reloaded(t, some), "12.7.6")
	if err != nil || !strings.HasPrefix(moved.Release(), "12.7.6") {
		t.Fatalf("got %v, %v", moved, err)
	}
	got, err := e.EvaluateWithObject(ctx, moved, map[string]any{"a": 1, "b": 2}, EvalOptions{Variables: map[string]any{"y": 2}})
	wantAnswer(t, true, got, err)
	back, err := e.WithRelease(ctx, moved, "")
	if err != nil || back.Release() != p.Release() {
		t.Errorf("no release isn't the default: %v, %v", back.Release(), err)
	}
	if q, err := e.PredicateWithSubstitutionVariables(ctx, p, nil); err != nil || !q.SameTree(p) {
		t.Errorf("no variables: %v, %v", q, err)
	}
	old, err := e.PredicateWithFormat(ctx, "a == $b", nil, ForRelease("10.4.11"))
	if err != nil {
		t.Fatal(err)
	}
	if q, err := e.PredicateWithSubstitutionVariables(ctx, old, map[string]any{"b": nil}); err != nil || len(q.Warnings()) != 1 || q.Warnings()[0].Code != CodeSubstitutionUnconfirmed {
		t.Errorf("a null on 10.4.11: %v, %v", q, err)
	}
	if _, err := e.PredicateWithSubstitutionVariables(ctx, p, map[string]any{"x": struct{}{}}); err == nil || !strings.Contains(err.Error(), `variables["x"]`) {
		t.Errorf("got %v", err)
	}
}

func TestEvaluateMany(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := mustCompile(t, e, "a < 3 AND now() == $now")
	// more items than one chunk takes, and one that is larger than a chunk
	objects := make([]any, 5000)
	for i := range objects {
		objects[i] = map[string]any{"a": i % 5}
	}
	objects[70] = map[string]any{"a": 1, "pad": strings.Repeat("x", 3<<20/2)}
	objects[71] = map[string]any{"a": "text"}
	now := time.Date(2020, 1, 1, 0, 0, 0, 0, time.UTC)
	opts := EvalOptions{Variables: map[string]any{"now": now}, Now: now}
	rs, err := e.EvaluateMany(ctx, p, objects, opts)
	if err != nil || len(rs) != len(objects) {
		t.Fatalf("%d results, %v", len(rs), err)
	}
	for i, r := range rs {
		want, err := e.EvaluateDetailed(ctx, p, objects[i], opts)
		if err != nil || !reflect.DeepEqual(r, want) {
			t.Fatalf("object %d: got %+v, want %+v, %v", i, r, want, err)
		}
	}
	if !rs[70].Value || rs[71].Error == nil {
		t.Errorf("got %+v and %+v", rs[70], rs[71])
	}

	if rs, err := e.EvaluateMany(ctx, p, nil, opts); err != nil || len(rs) != 0 {
		t.Errorf("no objects: %v, %v", rs, err)
	}
	if _, err := e.EvaluateMany(ctx, p, []any{1, map[string]any{"k": []any{1, make(chan int)}}}, opts); err == nil || !strings.Contains(err.Error(), `objects[1]["k"][1]: cannot encode a value of type chan int`) {
		t.Errorf("got %v", err)
	}
	// what the objects share fails the call as a whole
	var deep any = 1
	for i := 0; i < 200; i++ {
		deep = []any{deep}
	}
	if rs, err := e.EvaluateMany(ctx, p, []any{1}, EvalOptions{Variables: map[string]any{"v": deep}}); rs != nil || !errors.Is(err, ErrRequestInvalid) {
		t.Errorf("got %v, %v", rs, err)
	}
}

func TestBatchChunks(t *testing.T) {
	t.Parallel()
	run := func(lengths ...int) (chunks []int, got []int) {
		t.Helper()
		b := batch{
			send: func(_ int, items string) (response, error) {
				n := 0
				if items != "" {
					n = strings.Count(items, ",") + 1
				}
				if n > 1 && len(items) > chunkBytes {
					t.Errorf("%d items in %d bytes", n, len(items))
				}
				chunks = append(chunks, n)
				return response{Results: make([]evalResponse, n)}, nil
			},
			item: func(b *strings.Builder, i int) error {
				b.WriteString(strings.Repeat("1", lengths[i]))
				return nil
			},
			put: func(i int, _ evalResponse) { got = append(got, i) },
		}
		if err := b.run(len(lengths)); err != nil {
			t.Fatal(err)
		}
		return chunks, got
	}
	const third = chunkBytes / 3
	for _, c := range []struct {
		name    string
		lengths []int
		want    []int
	}{
		{"none", nil, []int{0}},
		{"by count", slices.Repeat([]int{1}, 2*chunkItems+1), []int{chunkItems, chunkItems, 1}},
		{"by length", slices.Repeat([]int{third - 1}, 7), []int{3, 3, 1}},
		{"large ones alone", []int{1, 1, 2 * chunkBytes, 2 * chunkBytes, 1, 1}, []int{2, 1, 1, 2}},
	} {
		chunks, got := run(c.lengths...)
		if !slices.Equal(chunks, c.want) || len(got) != len(c.lengths) || !slices.IsSorted(got) {
			t.Errorf("%s: chunks of %v items, want %v", c.name, chunks, c.want)
		}
	}
}

func TestWhatABatchSharesDoesNotCountForItsChunks(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	ps := make([]*NSPredicate, 20)
	for i := range ps {
		ps[i] = mustCompile(t, e, "a == %@", i)
	}
	large := strings.Repeat("x", 3<<20/2)
	// no instance is used twice, so the instances made are the calls made: one by id, which misses, and one with the encodings
	e.pool.KeepBytes = 0
	for name, batch := range map[string]func() ([]PredicateResult, error){
		"EvaluateAll": func() ([]PredicateResult, error) {
			return e.EvaluateAll(ctx, ps, map[string]any{"a": 3, "pad": large}, EvalOptions{})
		},
		"EvaluateMany": func() ([]PredicateResult, error) {
			objects := make([]any, 20)
			for i := range objects {
				objects[i] = map[string]any{"a": i}
			}
			return e.EvaluateMany(ctx, ps[3], objects, EvalOptions{Variables: map[string]any{"pad": large}})
		},
	} {
		// this takes the instance that is still there
		if _, err := e.ParsePredicate(ctx, "a == 1", PredicateOptions{}); err != nil {
			t.Fatal(err)
		}
		before := e.pool.Made.Load()
		rs, err := batch()
		if err != nil || len(rs) != 20 {
			t.Fatalf("%s: %d results, %v", name, len(rs), err)
		}
		for i, r := range rs {
			if r.Error != nil || r.Value != (i == 3) {
				t.Errorf("%s: item %d: %+v", name, i, r)
			}
		}
		if n := e.pool.Made.Load() - before; n != 2 {
			t.Errorf("%s: %d calls, want 2", name, n)
		}
	}
}

func TestAnErrorKeepsTheCreationWarnings(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	compile := func(format, release string) *NSPredicate {
		t.Helper()
		p, err := e.PredicateWithFormat(ctx, format, nil, ForRelease(release))
		if err != nil {
			t.Fatal(err)
		}
		return p
	}
	check := func(name string, err, want error, warning Code) *Error {
		t.Helper()
		var perr *Error
		if !errors.As(err, &perr) || !errors.Is(err, want) || len(perr.Warnings) != 1 || perr.Warnings[0].Code != warning || perr.Warnings[0].Message == "" {
			t.Fatalf("%s: got %#v", name, err)
		}
		return perr
	}
	_, err := e.PredicateWithFormat(ctx, "a ==", nil, ForRelease("15.5"))
	perr := check("Compile", err, ErrExpectedValue, CodeReleaseNotRecorded)
	if data, err := json.Marshal(perr); err != nil || string(data) != `{"code":"expected-value","message":"expected a value, found end of predicate","phase":"parse","position":4}` {
		t.Errorf("the JSON of an Error is %s, %v", data, err)
	}
	upper := compile("uppercase(a) == 'A'", "")
	_, err = e.WithRelease(ctx, upper, "10.4.5")
	check("WithRelease", err, ErrReleaseDoesntParse, CodeReleaseOlderThanRecordings)
	_, err = e.PredicateWithSubstitutionVariables(ctx, compile("-$b == -1", "10.4.5"), map[string]any{"b": nil})
	check("WithSubstitutionVariables", err, ErrSubstitutionChangesAnswer, CodeReleaseOlderThanRecordings)

	if _, err := e.PredicateWithFormat(ctx, "a ==", nil); !errors.As(err, &perr) || perr.Warnings != nil {
		t.Errorf("without a warning: %#v", err)
	}

	// an unmarshalled predicate that is refused when it is decoded
	refused := new(NSPredicate)
	if err := refused.UnmarshalJSON(tampered(t, upper, `"release":"27.2.1-26B131","requested":null`, `"release":"10.4.11-8S2167","requested":"10.4.5"`)); err != nil {
		t.Fatal(err)
	}
	_, err = e.WithRelease(ctx, refused, "")
	check("decoding", err, ErrReleaseDoesntParse, CodeReleaseOlderThanRecordings)

	// a failed EvaluatePredicate has no PredicateResult to give them in
	_, err = e.EvaluateWithObject(ctx, compile("a BEGINSWITH 'a'", "15.5"), map[string]any{"a": 5}, EvalOptions{})
	check("Evaluate", err, ErrStringOperatorTypes, CodeReleaseNotRecorded)
	_, err = e.EvaluateWithObject(ctx, refused, nil, EvalOptions{})
	check("Evaluate of a refused one", err, ErrReleaseDoesntParse, CodeReleaseOlderThanRecordings)
	if _, err := e.EvaluateWithObject(ctx, compile("a BEGINSWITH 'a'", ""), map[string]any{"a": 5}, EvalOptions{}); !errors.As(err, &perr) || perr.Warnings != nil {
		t.Errorf("Evaluate without a warning: %#v", err)
	}

	// in a PredicateResult the warnings are its own
	inResult := func(name string, r PredicateResult, err error, want error, warning Code) {
		t.Helper()
		if err != nil || !errors.Is(r.Error, want) || r.Error.Warnings != nil || len(r.Warnings) != 1 || r.Warnings[0].Code != warning {
			t.Errorf("%s: got %+v, %v", name, r, err)
		}
	}
	r, err := e.EvaluateDetailed(ctx, refused, nil, EvalOptions{})
	inResult("EvaluateDetailed of a refused one", r, err, ErrReleaseDoesntParse, CodeReleaseOlderThanRecordings)
	rs, err := e.EvaluateAll(ctx, []*NSPredicate{refused}, nil, EvalOptions{})
	inResult("EvaluateAll of a refused one", rs[0], err, ErrReleaseDoesntParse, CodeReleaseOlderThanRecordings)
	r, err = e.EvaluateDetailed(ctx, compile("$b == 1", "15.5"), nil, EvalOptions{})
	inResult("EvaluateDetailed", r, err, ErrVariableNotBound, CodeReleaseNotRecorded)
	r, err = e.EvaluatePredicate(ctx, "$b == 1", PredicateOptions{Release: "15.5"})
	inResult("Engine.EvaluatePredicate", r, err, ErrVariableNotBound, CodeReleaseNotRecorded)
}

func TestAnEmptyBatchHasWhatItSharesChecked(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := mustCompile(t, e, "a == 1")
	forged := new(NSPredicate)
	if err := forged.UnmarshalBinary(tampered(t, p, `"format":"a == 1"`, `"format":"a == 2"`)); err != nil {
		t.Fatal(err)
	}
	// a value that can be written and that nests deeper than the core reads
	deep := []any{}
	for range 200 {
		deep = []any{deep}
	}
	opts := EvalOptions{Variables: map[string]any{"v": deep}}
	if rs, err := e.EvaluateMany(ctx, p, nil, opts); rs != nil || !errors.Is(err, ErrRequestInvalid) {
		t.Errorf("EvaluateMany with a bad variable: %v, %v", rs, err)
	}
	// nothing is sent for a predicate that was refused either
	for _, ps := range [][]*NSPredicate{nil, {forged}} {
		if rs, err := e.EvaluateAll(ctx, ps, nil, opts); rs != nil || !errors.Is(err, ErrRequestInvalid) {
			t.Errorf("EvaluateAll of %d with a bad variable: %v, %v", len(ps), rs, err)
		}
	}
	if rs, err := e.EvaluateAll(ctx, nil, deep, EvalOptions{}); rs != nil || !errors.Is(err, ErrRequestInvalid) {
		t.Errorf("EvaluateAll with a bad object: %v, %v", rs, err)
	}
	many, err := e.EvaluateMany(ctx, p, nil, EvalOptions{})
	all, err2 := e.EvaluateAll(ctx, nil, 1, EvalOptions{})
	if many == nil || all == nil || len(many) != 0 || len(all) != 0 || err != nil || err2 != nil {
		t.Errorf("empty batches: %v, %v and %v, %v", many, err, all, err2)
	}
}

func TestEvaluateManyStopsWithItsContext(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	format, opts := slowMatch()
	p := mustCompile(t, e, "SELF == 1 OR "+format, opts.Arguments...)
	ctx, cancel := context.WithTimeout(context.Background(), 200*time.Millisecond)
	defer cancel()
	start := time.Now()
	rs, err := e.EvaluateMany(ctx, p, []any{1, 1, 2, 2, 2}, EvalOptions{})
	if rs != nil || !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("got %v, %v", rs, err)
	}
	if d := time.Since(start); d > 5*time.Second {
		t.Errorf("stopped after %v", d)
	}
	ctx, cancel = context.WithTimeout(context.Background(), 200*time.Millisecond)
	defer cancel()
	if rs, err := e.EvaluateAll(ctx, []*NSPredicate{p, p}, 2, EvalOptions{}); rs != nil || !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("EvaluateAll: got %v, %v", rs, err)
	}
}

func TestATrapInABatchIsItsItemsError(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	small, err := newEngine(ctx, 40)
	if err != nil {
		t.Fatal(err)
	}
	defer small.Close(ctx)
	p := mustCompile(t, small, "a == 1")
	objects := make([]any, 40)
	for i := range objects {
		objects[i] = map[string]any{"a": i % 2}
	}
	// one that doesn't fit in the memory at all, and one that does until it is read
	objects[7] = map[string]any{"a": strings.Repeat("x", 4<<20)}
	objects[20] = map[string]any{"a": strings.Repeat("x", 1000<<10)}
	rs, err := small.EvaluateMany(ctx, p, objects, EvalOptions{})
	if err != nil || len(rs) != len(objects) {
		t.Fatalf("%d results, %v", len(rs), err)
	}
	for i, r := range rs {
		if i == 7 || i == 20 {
			if !errors.Is(r.Error, ErrInternalError) || r.Error.Phase != "internal" || r.Value {
				t.Errorf("object %d: %+v", i, r)
			}
		} else if r.Error != nil || r.Value != (i%2 == 1) {
			t.Errorf("object %d: %+v", i, r)
		}
	}
	// alone, one is a failure of the engine and the other the caller's error
	for i, want := range map[int]error{20: ErrTrapped, 7: ErrRequestTooLarge} {
		if _, err := small.EvaluateDetailed(ctx, p, objects[i], EvalOptions{}); !errors.Is(err, want) {
			t.Errorf("object %d: got %v", i, err)
		}
	}

	// a predicate that is too large, among others
	e := sharedEngine(t)
	big := mustCompile(t, e, "a == %@", strings.Repeat("x", 3<<20/2))
	rs, err = small.EvaluateAll(ctx, []*NSPredicate{p, big, reloaded(t, big), p}, map[string]any{"a": 1}, EvalOptions{})
	if err != nil || len(rs) != 4 || !rs[0].Value || !errors.Is(rs[1].Error, ErrInternalError) || !errors.Is(rs[2].Error, ErrInternalError) || !rs[3].Value {
		t.Errorf("EvaluateAll: %+v, %v", rs, err)
	}
	// what the items share isn't an item's fault
	for i, want := range map[int]error{20: ErrTrapped, 7: ErrRequestTooLarge} {
		if rs, err := small.EvaluateAll(ctx, []*NSPredicate{p, p}, objects[i], EvalOptions{}); rs != nil || !errors.Is(err, want) {
			t.Errorf("EvaluateAll of object %d: %+v, %v", i, rs, err)
		}
	}
	if rs, err := small.EvaluateMany(ctx, big, []any{1, 2}, EvalOptions{}); rs != nil || !errors.Is(err, ErrRequestTooLarge) {
		t.Errorf("EvaluateMany of a large predicate: %+v, %v", rs, err)
	}
}

func TestALargePredicateIsSentEachTime(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := mustCompile(t, e, "a == %@ OR a == 1", strings.Repeat("x", 3<<20/2))
	object := map[string]any{"a": 1}
	got, err := e.EvaluateWithObject(ctx, p, object, EvalOptions{})
	wantAnswer(t, true, got, err)
	if remembered(t, e, p) {
		t.Fatal("the library remembers it, so this tests nothing")
	}
	rs, err := e.EvaluateMany(ctx, p, []any{object, 1}, EvalOptions{})
	if err != nil || len(rs) != 2 || !rs[0].Value {
		t.Errorf("EvaluateMany: %+v, %v", rs, err)
	}
	other := mustCompile(t, e, "a == 2")
	rs, err = e.EvaluateAll(ctx, []*NSPredicate{other, p, other, p}, object, EvalOptions{})
	if err != nil || len(rs) != 4 || rs[0].Value || !rs[1].Value || rs[2].Value || !rs[3].Value {
		t.Errorf("EvaluateAll: %+v, %v", rs, err)
	}
}

func TestAForgottenPredicateIsSentAgain(t *testing.T) {
	t.Parallel()
	home := sharedEngine(t)
	ctx := context.Background()
	object := map[string]any{"a": 5}
	ps := make([]*NSPredicate, 10)
	for i := range ps {
		ps[i] = mustCompile(t, home, "a == %@", i)
	}
	checkAll := func(e *Engine, ps []*NSPredicate) {
		t.Helper()
		rs, err := e.EvaluateAll(ctx, ps, object, EvalOptions{})
		if err != nil || len(rs) != len(ps) {
			t.Fatalf("%d results, %v", len(rs), err)
		}
		for i, r := range rs {
			if r.Error != nil || r.Value != (i%10 == 5) {
				t.Fatalf("predicate %d: %+v", i, r)
			}
		}
	}

	t.Run("a second instance", func(t *testing.T) {
		e, err := NewEngine(ctx, WithInstances(2))
		if err != nil {
			t.Fatal(err)
		}
		defer e.Close(ctx)
		p := mustCompile(t, e, "a == 5")
		busy, err := e.pool.Acquire(ctx, caller)
		if err != nil {
			t.Fatal(err)
		}
		if remembered(t, e, p) {
			t.Fatal("another instance knows the predicate, so this tests nothing")
		}
		got, err := e.EvaluateWithObject(ctx, p, object, EvalOptions{})
		wantAnswer(t, true, got, err)
		if !remembered(t, e, p) {
			t.Error("the second request didn't have it remembered")
		}
		e.pool.Release(busy)
	})
	t.Run("a batch", func(t *testing.T) {
		e := testEngine(t)
		rs, err := e.EvaluateMany(ctx, ps[5], []any{object, 1}, EvalOptions{})
		if err != nil || !rs[0].Value || !remembered(t, e, ps[5]) {
			t.Errorf("got %+v, %v", rs, err)
		}
	})
	t.Run("some of many", func(t *testing.T) {
		e := testEngine(t)
		for _, i := range []int{0, 5, 6} {
			if _, err := e.EvaluateWithObject(ctx, ps[i], object, EvalOptions{}); err != nil {
				t.Fatal(err)
			}
		}
		if remembered(t, e, ps[1]) || !remembered(t, e, ps[5]) {
			t.Fatal("not some of them are remembered")
		}
		checkAll(e, ps)
		if !remembered(t, e, ps[1]) {
			t.Error("the second request didn't have it remembered")
		}
	})
	t.Run("more than are remembered", func(t *testing.T) {
		e, err := NewEngine(ctx, WithInstances(1))
		if err != nil {
			t.Fatal(err)
		}
		defer e.Close(ctx)
		many := make([]*NSPredicate, 1100)
		for i := range many {
			many[i] = mustCompile(t, e, "a == %@ AND $i == %@", i%10, i)
		}
		if remembered(t, e, many[0]) || !remembered(t, e, many[1099]) {
			t.Fatal("not some of them are remembered")
		}
		got, err := e.EvaluateWithObject(ctx, many[5], object, EvalOptions{Variables: map[string]any{"i": 5}})
		wantAnswer(t, true, got, err)
		for round := 0; round < 2; round++ {
			rs, err := e.EvaluateAll(ctx, many, object, EvalOptions{Variables: map[string]any{"i": 1095}})
			if err != nil {
				t.Fatal(err)
			}
			for i, r := range rs {
				if r.Error != nil || r.Value != (i == 1095) {
					t.Fatalf("predicate %d: %+v", i, r)
				}
			}
		}
	})
}

func TestEvaluateAll(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	if rs, err := e.EvaluateAll(ctx, nil, nil, EvalOptions{}); err != nil || len(rs) != 0 {
		t.Errorf("no predicates: %v, %v", rs, err)
	}
	ps := []*NSPredicate{mustCompile(t, e, "a == 1"), mustCompile(t, e, "$missing == 1"), reloaded(t, mustCompile(t, e, "now() == $n"))}
	now := time.Date(2020, 1, 1, 0, 0, 0, 0, time.UTC)
	rs, err := e.EvaluateAll(ctx, ps, map[string]any{"a": 1}, EvalOptions{Variables: map[string]any{"n": now}, Now: now})
	if err != nil || len(rs) != 3 || !rs[0].Value || !errors.Is(rs[1].Error, ErrVariableNotBound) || !rs[2].Value {
		t.Errorf("got %+v, %v", rs, err)
	}
	if _, err := e.EvaluateAll(ctx, ps, map[string]any{"a": struct{ X int }{}}, EvalOptions{}); err == nil || !strings.Contains(err.Error(), `object["a"]: cannot encode the struct`) {
		t.Errorf("got %v", err)
	}
}

func TestConcurrentEvaluate(t *testing.T) {
	t.Parallel()
	e := sharedEngine(t)
	ctx := context.Background()
	p := reloaded(t, mustCompile(t, e, "a == 1 AND name BEGINSWITH 'x' AND #size > 2.5"))
	objects := make([]any, 7)
	want := make([]bool, len(objects))
	for i := range objects {
		objects[i] = map[string]any{"a": i % 2, "name": "xyz"[i%3:], "size": float64(i)}
		r, err := e.EvaluatePredicate(ctx, "a == 1 AND name BEGINSWITH 'x' AND #size > 2.5", PredicateOptions{Object: objects[i]})
		if err != nil || r.Error != nil {
			t.Fatal(r, err)
		}
		want[i] = r.Value
	}
	var wg sync.WaitGroup
	for g := 0; g < 64; g++ {
		wg.Go(func() {
			for i := 0; i < 500; i++ {
				n := (g + i) % len(objects)
				got, err := e.EvaluateWithObject(ctx, p, objects[n], EvalOptions{})
				if err != nil || got != want[n] {
					t.Errorf("object %d: got %v, %v", n, got, err)
					return
				}
				_ = p.Warnings()
				_ = p.Hash()
			}
		})
	}
	wg.Wait()
}

// The three clauses of a typical filter, for the benchmarks.
const benchFormat = "a == 1 AND name BEGINSWITH 'x' AND #size > 2.5"

var benchObject = map[string]any{"a": 1, "name": "xyz", "size": 3.5}

func benchEngine(b *testing.B) *Engine {
	b.Helper()
	e, err := NewEngine(context.Background())
	if err != nil {
		b.Fatal(err)
	}
	b.Cleanup(func() { e.Close(context.Background()) })
	return e
}

func BenchmarkOneShot(b *testing.B) {
	e := benchEngine(b)
	for b.Loop() {
		if r, err := e.EvaluatePredicate(context.Background(), benchFormat, PredicateOptions{Object: benchObject}); err != nil || !r.Value {
			b.Fatal(r, err)
		}
	}
}

func BenchmarkCompiled(b *testing.B) {
	e := benchEngine(b)
	p, err := e.PredicateWithFormat(context.Background(), benchFormat, nil)
	if err != nil {
		b.Fatal(err)
	}
	for _, goroutines := range []int{1, 8} {
		b.Run(fmt.Sprintf("goroutines=%d", goroutines), func(b *testing.B) {
			var wg sync.WaitGroup
			for g := 0; g < goroutines; g++ {
				wg.Go(func() {
					for i := g; i < b.N; i += goroutines {
						if ok, err := e.EvaluateWithObject(context.Background(), p, benchObject, EvalOptions{}); err != nil || !ok {
							b.Error(ok, err)
							return
						}
					}
				})
			}
			wg.Wait()
		})
	}
}
