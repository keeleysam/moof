package foundation

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"strings"
	"sync"
	"testing"
	"time"
)

func testEngine(t *testing.T) *Engine {
	t.Helper()
	e, err := NewEngine(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { e.Close(context.Background()) })
	return e
}

func mustEval(t *testing.T, e *Engine, format string, opts PredicateOptions) PredicateResult {
	t.Helper()
	r, err := e.EvaluatePredicate(context.Background(), format, opts)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

func TestNative(t *testing.T) {
	e := testEngine(t)
	ctx := context.Background()

	t.Run("integer object", func(t *testing.T) {
		r := mustEval(t, e, "a == 4", PredicateOptions{Object: map[string]any{"a": 4}})
		if r.Error != nil || !r.Value {
			t.Fatalf("got %+v", r)
		}
	})

	t.Run("integer versus real division", func(t *testing.T) {
		r := mustEval(t, e, "a / 3 == 1", PredicateOptions{Object: map[string]any{"a": 4}})
		if r.Error != nil || !r.Value {
			t.Fatalf("int: %+v", r)
		}
		r = mustEval(t, e, "a / 3 == 1", PredicateOptions{Object: map[string]any{"a": float64(4)}})
		if r.Error != nil || r.Value {
			t.Fatalf("real: %+v", r)
		}
	})

	t.Run("parse error position counts characters", func(t *testing.T) {
		r := mustEval(t, e, `"😀" ==`, PredicateOptions{})
		if r.Error == nil || r.Error.Phase != "parse" || r.Error.Position == nil || *r.Error.Position != 6 {
			t.Fatalf("got %+v", r)
		}
		p, err := e.ParsePredicate(ctx, `"😀" ==`, PredicateOptions{})
		if err != nil || p.OK || p.Error == nil || p.Error.Position == nil || *p.Error.Position != 6 {
			t.Fatalf("parse: %+v %v", p, err)
		}
	})

	t.Run("deep nesting is an error and the engine survives", func(t *testing.T) {
		r := mustEval(t, e, strings.Repeat("(", 100000), PredicateOptions{})
		if r.Error == nil {
			t.Fatalf("got %+v", r)
		}
		r = mustEval(t, e, "a == 4", PredicateOptions{Object: map[string]any{"a": 4}})
		if !r.Value {
			t.Fatalf("after: %+v", r)
		}
	})

	t.Run("now works without now", func(t *testing.T) {
		r := mustEval(t, e, "now() > %@", PredicateOptions{Arguments: []any{time.Date(2020, 1, 1, 0, 0, 0, 0, time.UTC)}})
		if r.Error != nil || !r.Value {
			t.Fatalf("got %+v", r)
		}
		r = mustEval(t, e, "now() == now()", PredicateOptions{})
		if r.Error != nil {
			t.Fatalf("got %+v", r)
		}
	})

	t.Run("unrecorded release warns", func(t *testing.T) {
		r := mustEval(t, e, "a == 4", PredicateOptions{Object: map[string]any{"a": 4}, Release: "15.5"})
		if r.Error != nil || len(r.Warnings) == 0 {
			t.Fatalf("got %+v", r)
		}
	})

	t.Run("arguments, variables and dates", func(t *testing.T) {
		r := mustEval(t, e, "%K == %@ AND $v == 2 AND d == %@", PredicateOptions{
			Arguments: []any{KeyPath("a"), 4, time.Date(2001, 1, 1, 0, 0, 0, 500, time.UTC)},
			Object:    map[string]any{"a": 4, "d": time.Date(2001, 1, 1, 0, 0, 0, 500, time.UTC)},
			Variables: map[string]any{"v": 2},
		})
		if r.Error != nil || !r.Value {
			t.Fatalf("got %+v", r)
		}
	})

	t.Run("releases", func(t *testing.T) {
		rs, err := e.Releases(ctx)
		if err != nil || len(rs) == 0 {
			t.Fatalf("%v %v", rs, err)
		}
		defaults := 0
		for _, r := range rs {
			if r.Default {
				defaults++
			}
		}
		if defaults != 1 {
			t.Fatalf("defaults = %d", defaults)
		}
	})
}

type (
	named      string
	namedUint  uint8
	namedFloat float32
	namedBool  bool
	namedBytes []byte
)

func TestEncoding(t *testing.T) {
	seven := 7
	pointer := &seven
	ok := []struct {
		name string
		in   any
		want string
	}{
		{"nil", nil, `null`},
		{"bool", true, `true`},
		{"int8", int8(-3), `-3`},
		{"uint64 max int64", uint64(math.MaxInt64), `9223372036854775807`},
		{"min int64", int64(math.MinInt64), `-9223372036854775808`},
		{"whole real", 4.0, `{"real":"4"}`},
		{"negative zero", math.Copysign(0, -1), `{"real":"-0"}`},
		{"nan", math.NaN(), `{"real":"NaN"}`},
		{"inf", math.Inf(1), `{"real":"+Inf"}`},
		{"-inf", math.Inf(-1), `{"real":"-Inf"}`},
		{"small", 1e-7, `{"real":"1e-7"}`},
		{"large", 1e21, `{"real":"1e+21"}`},
		{"float32", float32(1.5), `{"real":"1.5"}`},
		{"string", "a<b\"\n", `"a<b\"\n"`},
		{"date whole", time.Date(2001, 1, 1, 0, 0, 0, 0, time.UTC), `{"date":"2001-01-01T00:00:00Z"}`},
		{"date nanos", time.Date(2001, 1, 1, 0, 0, 0, 500000000, time.FixedZone("x", 3600)), `{"date":"2000-12-31T23:00:00.5Z"}`},
		{"data", []byte{0, 1, 2, 255}, `{"data":"AAEC/w=="}`},
		{"empty data", []byte{}, `{"data":""}`},
		{"array", []any{1, "a"}, `[1,"a"]`},
		{"dictionary sorted", map[string]any{"b": 1, "a": 2}, `{"dictionary":{"a":2,"b":1}}`},
		{"tag-named keys", map[string]any{"real": "x"}, `{"dictionary":{"real":"x"}}`},
		{"int key", map[string]any{"int": 1, "date": 2}, `{"dictionary":{"date":2,"int":1}}`},
		{"string escapes", "\x01\t\\\u2028é<", "\"\\u0001\\t\\\\\u2028é<\""},
		{"json integer", json.Number("7"), `7`},
		{"json negative zero", json.Number("-0"), `0`},
		{"json real", json.Number("7.0"), `{"real":"7"}`},
		{"json exponent", json.Number("7e0"), `{"real":"7"}`},
		{"json past int64", json.Number("9223372036854775808"), `{"real":"9223372036854776000"}`},
		{"raw", json.RawMessage(` {"b": [1, 1.0, null, true], "real": "x"} `), `{"dictionary":{"b":[1,{"real":"1"},null,true],"real":"x"}}`},
		{"no raw", json.RawMessage(nil), `null`},
		{"typed map", map[string]string{"b": "x", "a": "y"}, `{"dictionary":{"a":"y","b":"x"}}`},
		{"typed keys", map[named]*int{"b": nil, "a": &seven}, `{"dictionary":{"a":7,"b":null}}`},
		{"typed slice", []int{1, 2}, `[1,2]`},
		{"typed slices of maps", []map[string]float32{{"a": 1}}, `[{"dictionary":{"a":{"real":"1"}}}]`},
		{"nil slice", []string(nil), `[]`},
		{"nil map", map[string]int(nil), `{"dictionary":{}}`},
		{"named string", named("x"), `"x"`},
		{"named integer", 2 * time.Microsecond, `2000`},
		{"named unsigned", namedUint(2), `2`},
		{"named real", namedFloat(2), `{"real":"2"}`},
		{"named bool", namedBool(true), `true`},
		{"named bytes", namedBytes("x"), `{"data":"eA=="}`},
		{"pointer", &seven, `7`},
		{"pointer to a pointer", &pointer, `7`},
		{"nil pointer", (*int)(nil), `null`},
		{"pointer to a time", &time.Time{}, `{"date":"0001-01-01T00:00:00Z"}`},
	}
	for _, c := range ok {
		var b strings.Builder
		if err := encode(&b, c.in); err != nil {
			t.Errorf("%s: %v", c.name, err)
		} else if b.String() != c.want {
			t.Errorf("%s: got %s want %s", c.name, b.String(), c.want)
		}
	}
	bad := map[string]any{
		"uint64 over":    uint64(math.MaxInt64) + 1,
		"uint max":       ^uint(0),
		"year 10000":     time.Date(10000, 1, 1, 0, 0, 0, 0, time.UTC),
		"year -1":        time.Date(-1, 1, 1, 0, 0, 0, 0, time.UTC),
		"struct":         struct{}{},
		"chan":           make(chan int),
		"map[int]string": map[int]string{1: "a"},
		"[1]int":         [1]int{1},
		"a key path":     KeyPath("a"),
		"bad utf8":       "\xff",
		"bad utf8 key":   map[string]string{"\xff": "a"},
		"bad number":     json.Number("x"),
		"spaced number":  json.Number(" 1"),
		"hex number":     json.Number("0x1p4"),
		"infinite":       json.Number("Infinity"),
		"empty number":   json.Number(""),
		"huge number":    json.Number("1e999"),
		"bad raw":        json.RawMessage(`{"a":`),
		"two raws":       json.RawMessage(`1 2`),
		"bad utf8 raw":   json.RawMessage("\"\xff\""),
		"nested bad":     []any{map[string]any{"a": uint64(math.MaxUint64)}},
	}
	for name, v := range bad {
		var b strings.Builder
		if err := encode(&b, v); err == nil {
			t.Errorf("%s: want an error, got %s", name, b.String())
		}
	}
}

func TestConcurrent(t *testing.T) {
	e := testEngine(t)
	var wg sync.WaitGroup
	errs := make(chan string, 8*200)
	for g := 0; g < 8; g++ {
		wg.Add(1)
		go func(g int) {
			defer wg.Done()
			for i := 0; i < 200; i++ {
				n := g*1000 + i
				r, err := e.EvaluatePredicate(context.Background(), "a == %@", PredicateOptions{Arguments: []any{n}, Object: map[string]any{"a": n}})
				if err != nil || r.Error != nil || !r.Value {
					errs <- "bad result"
				}
				r, err = e.EvaluatePredicate(context.Background(), "a == %@", PredicateOptions{Arguments: []any{n + 1}, Object: map[string]any{"a": n}})
				if err != nil || r.Error != nil || r.Value {
					errs <- "bad negative result"
				}
			}
		}(g)
	}
	wg.Wait()
	close(errs)
	if n := len(errs); n > 0 {
		t.Fatalf("%d failures, first: %s", n, <-errs)
	}
}

func TestTrapRebuildsInstance(t *testing.T) {
	e := testEngine(t)
	ctx := context.Background()
	/*
		Poison the instance by telling its module to stop, underneath the engine: the next call panics.

		Taking the module away would do that too, but reading a nil pointer can end the process on Windows, even with a recover (golang.org/issue/81238).
	*/
	stopped, cancel := context.WithCancel(ctx)
	cancel()
	e.pool.Idle[0].Module.InterruptOn(stopped)
	if _, err := e.EvaluatePredicateJSON(ctx, []byte(`{"format":"a == 1","object":{"dictionary":{"a":1}}}`)); !errors.Is(err, ErrTrapped) {
		t.Fatal("want an error from the poisoned instance")
	}
	out, err := e.EvaluatePredicateJSON(ctx, []byte(`{"format":"a == 1","object":{"dictionary":{"a":1}},"now":"2026-12-20T00:00:00Z"}`))
	if err != nil || !strings.Contains(string(out), `"result":true`) {
		t.Fatalf("after rebuild: %s %v", out, err)
	}
}

func TestRealTrapReturnsErrorAndRecovers(t *testing.T) {
	ctx := context.Background()
	// A tiny memory cap lets the request be written but makes evaluation run out of memory, which aborts the module (panic=abort).
	e, err := newEngine(ctx, 40)
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	big := `{"format":"` + strings.Repeat("a", 1<<20) + ` == 1","now":"2026-12-20T00:00:00Z"}`
	if _, err := e.EvaluatePredicateJSON(ctx, []byte(big)); err == nil {
		t.Fatal("want an error from the trapped call")
	}
	out, err := e.EvaluatePredicateJSON(ctx, []byte(`{"format":"a == 1","object":{"dictionary":{"a":1}},"now":"2026-12-20T00:00:00Z"}`))
	if err != nil || !strings.Contains(string(out), `"result":true`) {
		t.Fatalf("after trap: %s %v", out, err)
	}
}

func TestCodes(t *testing.T) {
	e := testEngine(t)
	r := mustEval(t, e, "a ==", PredicateOptions{})
	if r.Error == nil || r.Error.Code != CodeExpectedValue {
		t.Fatalf("error = %v, want code %s", r.Error, CodeExpectedValue)
	}
	wrapped := fmt.Errorf("checking: %w", r.Error)
	if !errors.Is(wrapped, ErrExpectedValue) || errors.Is(wrapped, ErrExpectedKey) {
		t.Errorf("errors.Is doesn't match %v by its code", wrapped)
	}
	// a successful result's Error is a nil *Error, which is a non-nil error that no sentinel matches
	ok := mustEval(t, e, "1 == 1", PredicateOptions{})
	parsed, err := e.ParsePredicate(context.Background(), "1 == 1", PredicateOptions{})
	if err != nil {
		t.Fatal(err)
	}
	for _, none := range []*Error{ok.Error, parsed.Error} {
		if none != nil || errors.Is(none, ErrExpectedKey) {
			t.Errorf("errors.Is matches the error %v of a success", none)
		}
		if got := error(none).Error(); got != "<nil>" {
			t.Errorf("Error() of no error = %q", got)
		}
	}
	r = mustEval(t, e, "1 == 1", PredicateOptions{Release: "15.5"})
	if len(r.Warnings) != 1 || r.Warnings[0].Code != CodeReleaseNotRecorded {
		t.Errorf("warnings = %v, want %s", r.Warnings, CodeReleaseNotRecorded)
	}
}
