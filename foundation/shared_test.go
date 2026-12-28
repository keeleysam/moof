package foundation

import (
	"context"
	"errors"
	"sync"
	"testing"
)

// The names of Apple's API need no engine, and what they answer is what an engine answers.
func TestWithoutAnEngine(t *testing.T) {
	p, err := PredicateWithFormat("%K > %d AND $x == 1", KeyPath("age"), 18)
	if err != nil {
		t.Fatal(err)
	}
	object := map[string]any{"age": 30}
	got, err := p.EvaluateWithObject(object, map[string]any{"x": 1})
	wantAnswer(t, true, got, err)
	// a later map counts, and none of them is changed
	first := map[string]any{"x": 1}
	got, err = p.EvaluateWithObject(object, first, map[string]any{"x": 2})
	wantAnswer(t, false, got, err)
	if first["x"] != 1 {
		t.Error("the caller's map was changed")
	}
	if _, err := p.EvaluateWithObject(object); !errors.Is(err, ErrVariableNotBound) {
		t.Errorf("without the variable: %v", err)
	}

	bound, err := p.PredicateWithSubstitutionVariables(first)
	if err != nil {
		t.Fatal(err)
	}
	got, err = bound.EvaluateWithObject(object)
	wantAnswer(t, true, got, err)
	moved, err := bound.WithRelease("12.7.6")
	if err != nil || moved.Release() == p.Release() {
		t.Errorf("WithRelease gave %v, %v", moved, err)
	}
	if r, err := moved.EvaluateDetailed(object, EvalOptions{}); err != nil || !r.Value || r.Release != moved.Release() {
		t.Errorf("EvaluateDetailed gave %+v, %v", r, err)
	}
	if rs, err := p.EvaluateMany([]any{object, nil}, EvalOptions{Variables: first}); err != nil || len(rs) != 2 || !rs[0].Value || rs[1].Value {
		t.Errorf("EvaluateMany gave %+v, %v", rs, err)
	}

	for _, value := range []bool{true, false} {
		p, err := PredicateWithValue(value)
		if err != nil {
			t.Fatal(err)
		}
		got, err := p.EvaluateWithObject(nil)
		wantAnswer(t, value, got, err)
	}
	if _, err := PredicateWithFormat("a =="); !errors.Is(err, ErrExpectedValue) {
		t.Errorf("a format that is wrong: %v", err)
	}
	if _, err := (*NSPredicate)(nil).EvaluateWithObject(nil); !errors.Is(err, ErrZeroPredicate) {
		t.Errorf("a nil predicate: %v", err)
	}
}

// Whichever goroutine is first makes the one shared engine, which nothing closes.
func TestTheSharedEngineIsMadeOnceAndStaysOpen(t *testing.T) {
	old := shared.engine.Swap(nil)
	// The engine that is made here is over the same pool as any other, so there is nothing to close.
	t.Cleanup(func() {
		if old != nil {
			shared.engine.Store(old)
		}
	})

	const goroutines = 32
	engines := make([]*Engine, goroutines)
	start := make(chan struct{})
	var wg sync.WaitGroup
	for n := range goroutines {
		wg.Go(func() {
			<-start
			p, err := PredicateWithFormat("a == %d", n)
			if err != nil {
				t.Error(err)
				return
			}
			for i := range goroutines {
				if ok, err := p.EvaluateWithObject(map[string]any{"a": i}); err != nil || ok != (i == n) {
					t.Errorf("a == %d for %d: %v, %v", n, i, ok, err)
				}
			}
			engines[n], _ = SharedEngine()
		})
	}
	close(start)
	wg.Wait()
	for n, e := range engines {
		if e == nil || e != engines[0] {
			t.Fatalf("goroutine %d has the engine %p, not %p", n, e, engines[0])
		}
	}

	ctx := context.Background()
	own, err := NewEngine(ctx)
	if err != nil {
		t.Fatal(err)
	}
	p, err := own.PredicateWithFormat(ctx, "a == 1", nil)
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range []*Engine{own, engines[0]} {
		if err := e.Close(ctx); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := own.EvaluateWithObject(ctx, p, nil, EvalOptions{}); !errors.Is(err, ErrEngineClosed) {
		t.Errorf("the closed engine: %v", err)
	}
	got, err := p.EvaluateWithObject(map[string]any{"a": 1})
	wantAnswer(t, true, got, err)
}
