package foundation

import (
	"context"
	"errors"
	"runtime"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/keeleysam/moof/internal/core"
)

// bigRequest is a format that a small memory takes in but can't parse.
var bigRequest = []byte(`{"format":"` + strings.Repeat("a", 1<<20) + ` == 1","now":"2026-12-20T00:00:00Z"}`)

func TestWithInstances(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	if _, err := NewEngine(ctx, WithInstances(0)); err == nil {
		t.Error("no instances: want an error")
	}
	if got, want := cap(testEngine(t).pool.Slots), min(runtime.NumCPU(), 8); got != want {
		t.Errorf("the default is %d instances, want %d", got, want)
	}
}

func TestInstancesAreMadeWhenNeeded(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(3))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	for i := 0; i < 20; i++ {
		if _, err := e.ParsePredicate(ctx, "a == 1", PredicateOptions{}); err != nil {
			t.Fatal(err)
		}
	}
	if n := e.pool.Made.Load(); n != 1 {
		t.Errorf("%d instances for one call at a time", n)
	}
	var held []*core.Instance
	for i := 0; i < 3; i++ {
		in, err := e.pool.Acquire(ctx, caller)
		if err != nil {
			t.Fatal(err)
		}
		held = append(held, in)
	}
	if n := e.pool.Made.Load(); n != 3 {
		t.Errorf("%d instances for three calls at once", n)
	}
	// a fourth waits, for as long as its context lets it
	short, cancel := context.WithTimeout(ctx, 20*time.Millisecond)
	defer cancel()
	if _, err := e.ParsePredicate(short, "a == 1", PredicateOptions{}); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("got %v", err)
	}
	// the one used last is used next
	for _, in := range held {
		e.pool.Release(in)
	}
	in, err := e.pool.Acquire(ctx, caller)
	if err != nil || in != held[2] {
		t.Errorf("got another instance than the last one used, %v", err)
	}
	e.pool.Release(in)
}

func TestClose(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	p := mustCompile(t, e, "a == 1")
	running, err := e.pool.Acquire(ctx, caller)
	if err != nil {
		t.Fatal(err)
	}
	waiting := make(chan error, 1)
	go func() {
		_, err := e.EvaluateWithObject(ctx, p, nil, EvalOptions{})
		waiting <- err
	}()
	closed := make(chan error, 2)
	for range 2 {
		go func() { closed <- e.Close(ctx) }()
	}
	// the waiting call is refused at once, and Close waits for the running one
	if err := <-waiting; !errors.Is(err, ErrEngineClosed) {
		t.Errorf("a waiting call: %v", err)
	}
	select {
	case <-closed:
		t.Error("Close didn't wait for the running call")
	case <-time.After(20 * time.Millisecond):
	}
	if _, err := running.Call(ctx, "releases"); err != nil {
		t.Errorf("the running call: %v", err)
	}
	e.pool.Release(running)
	for range 2 {
		if err := <-closed; err != nil {
			t.Error(err)
		}
	}
	if _, err := e.PredicateWithFormat(ctx, "a == 1", nil); !errors.Is(err, ErrEngineClosed) {
		t.Errorf("Compile: %v", err)
	}
	if _, err := e.Releases(ctx); !errors.Is(err, ErrEngineClosed) {
		t.Errorf("Releases: %v", err)
	}
	if err := e.Close(ctx); err != nil {
		t.Errorf("closing again: %v", err)
	}
}

// closeWithin is Close with a deadline, and fails the test if it goes on long after that.
func closeWithin(t *testing.T, ctx context.Context, e *Engine, d time.Duration) error {
	t.Helper()
	ctx, cancel := context.WithTimeout(ctx, d)
	defer cancel()
	done := make(chan error, 1)
	go func() { done <- e.Close(ctx) }()
	select {
	case err := <-done:
		return err
	case <-time.After(d + 3*time.Second):
		t.Fatalf("Close with a deadline of %v is still waiting", d)
		return nil
	}
}

func TestCloseWaitsNoLongerThanItsContext(t *testing.T) {
	before := runtime.NumGoroutine()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(2))
	if err != nil {
		t.Fatal(err)
	}
	// one call that is held, and one that really runs
	held, err := e.pool.Acquire(ctx, caller)
	if err != nil {
		t.Fatal(err)
	}
	running, stop := context.WithCancel(ctx)
	defer stop()
	slow := make(chan error, 1)
	go func() {
		format, opts := slowMatch()
		_, err := e.EvaluatePredicate(running, format, opts)
		slow <- err
	}()
	for len(e.pool.Slots) < 2 {
		time.Sleep(time.Millisecond)
	}

	if err := closeWithin(t, ctx, e, 20*time.Millisecond); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("the first Close: %v", err)
	}
	if _, err := e.ParsePredicate(ctx, "a == 1", PredicateOptions{}); !errors.Is(err, ErrEngineClosed) {
		t.Errorf("a call after it: %v", err)
	}

	// two at once, each with its own deadline
	patient := make(chan error, 1)
	go func() { patient <- e.Close(ctx) }()
	if err := closeWithin(t, ctx, e, 20*time.Millisecond); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("the impatient Close: %v", err)
	}
	stop()
	if err := <-slow; !errors.Is(err, context.Canceled) {
		t.Errorf("the slow call: %v", err)
	}
	select {
	case err := <-patient:
		t.Errorf("the patient Close didn't wait for the held call: %v", err)
	case <-time.After(20 * time.Millisecond):
	}
	// the runtime is still open for the call that runs
	if _, err := held.Call(ctx, "releases"); err != nil {
		t.Errorf("the held call: %v", err)
	}
	e.pool.Release(held)
	if err := <-patient; err != nil {
		t.Errorf("the patient Close: %v", err)
	}

	// it is closed now, so even a context that is done doesn't matter
	done, cancel := context.WithCancel(ctx)
	cancel()
	for range 20 {
		if err := e.Close(done); err != nil {
			t.Fatalf("closing again: %v", err)
		}
	}
	if made, freed := e.pool.Made.Load(), e.pool.Dropped.Load(); made != freed {
		t.Errorf("%d instances made and %d closed", made, freed)
	}
	noMoreGoroutines(t, before)
}

func TestCloseFinishesWithoutAnotherClose(t *testing.T) {
	before := runtime.NumGoroutine()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(2))
	if err != nil {
		t.Fatal(err)
	}
	held, err := e.pool.Acquire(ctx, caller)
	if err != nil {
		t.Fatal(err)
	}
	if err := closeWithin(t, ctx, e, time.Millisecond); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("got %v", err)
	}
	e.pool.Release(held)
	// Goroutines of earlier tests may still be ending, so their number says nothing about this engine until its instance is closed.
	for deadline := time.Now().Add(5 * time.Second); e.pool.Made.Load() != e.pool.Dropped.Load(); time.Sleep(time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("%d instances made and %d closed", e.pool.Made.Load(), e.pool.Dropped.Load())
		}
	}
	noMoreGoroutines(t, before)
}

func TestCloseOfAnIdleEngineNeedsNoTime(t *testing.T) {
	t.Parallel()
	e, err := NewEngine(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	done, cancel := context.WithCancel(context.Background())
	cancel()
	if err := e.Close(done); err != nil {
		t.Errorf("got %v", err)
	}
}

func noMoreGoroutines(t *testing.T, than int) {
	t.Helper()
	for deadline := time.Now().Add(5 * time.Second); runtime.NumGoroutine() > than; time.Sleep(time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("%d goroutines, %d before", runtime.NumGoroutine(), than)
		}
	}
}

func TestAnInstanceWithMuchMemoryIsNotKept(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	if e.pool.KeepBytes != 256<<20 {
		t.Errorf("an instance is kept up to %d bytes", e.pool.KeepBytes)
	}
	e.pool.KeepBytes = 8 << 20
	p := mustCompile(t, e, "a == 1")
	evaluate := func(object any) {
		t.Helper()
		if _, err := e.EvaluateWithObject(ctx, p, object, EvalOptions{}); err != nil {
			t.Fatal(err)
		}
	}
	evaluate(map[string]any{"a": 1})
	if e.pool.Made.Load() != 1 || e.pool.Dropped.Load() != 0 {
		t.Fatalf("%d made, %d closed after a small call", e.pool.Made.Load(), e.pool.Dropped.Load())
	}
	evaluate(map[string]any{"a": strings.Repeat("x", 8<<20)})
	if e.pool.Made.Load() != 1 || e.pool.Dropped.Load() != 1 {
		t.Errorf("%d made, %d closed after a large call", e.pool.Made.Load(), e.pool.Dropped.Load())
	}
	evaluate(map[string]any{"a": 1})
	if e.pool.Made.Load() != 2 {
		t.Errorf("%d made after another call", e.pool.Made.Load())
	}
}

func TestATrapDoesNotDisturbOtherCalls(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := newEngine(ctx, 40, WithInstances(4))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	p := mustCompile(t, e, "a == 1")
	var wg sync.WaitGroup
	for range 2 {
		wg.Go(func() {
			for i := 0; i < 20; i++ {
				if _, err := e.EvaluatePredicateJSON(ctx, bigRequest); !errors.Is(err, ErrTrapped) {
					t.Errorf("the large call: %v", err)
				}
			}
		})
		wg.Go(func() {
			for i := 0; i < 20; i++ {
				short, cancel := context.WithTimeout(ctx, time.Duration(i)*20*time.Microsecond)
				if _, err := e.EvaluateWithObject(short, p, nil, EvalOptions{}); err != nil && !errors.Is(err, context.DeadlineExceeded) {
					t.Errorf("the short call: %v", err)
				}
				cancel()
			}
		})
	}
	for range 4 {
		wg.Go(func() {
			for i := 0; i < 500; i++ {
				if ok, err := e.EvaluateWithObject(ctx, p, map[string]any{"a": i % 2}, EvalOptions{}); err != nil || ok != (i%2 == 1) {
					t.Errorf("another call: %v, %v", ok, err)
				}
			}
		})
	}
	wg.Wait()
}

func TestNothingIsLeftAfterClose(t *testing.T) {
	before := runtime.NumGoroutine()
	ctx := context.Background()
	e, err := newEngine(ctx, 40, WithInstances(4))
	if err != nil {
		t.Fatal(err)
	}
	p := mustCompile(t, e, "a == 1")
	var wg sync.WaitGroup
	for range 8 {
		wg.Go(func() {
			for i := 0; i < 50; i++ {
				cancellable, cancel := context.WithCancel(ctx)
				if _, err := e.EvaluateWithObject(cancellable, p, nil, EvalOptions{}); err != nil {
					t.Error(err)
				}
				cancel()
				if i%10 == 0 {
					e.EvaluatePredicateJSON(ctx, bigRequest)
				}
			}
		})
	}
	wg.Wait()
	if made, freed := e.pool.Made.Load(), e.pool.Dropped.Load(); made-freed > 4 || freed == 0 {
		t.Errorf("%d instances made and %d closed, for at most 4", made, freed)
	}
	if err := e.Close(ctx); err != nil {
		t.Fatal(err)
	}
	if made, freed := e.pool.Made.Load(), e.pool.Dropped.Load(); made != freed {
		t.Errorf("%d instances made and %d closed", made, freed)
	}
	noMoreGoroutines(t, before)
}

func TestARequestTooLargeForAnInstance(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	e, err := newEngine(ctx, 40, WithInstances(1))
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	limit := int(e.pool.LimitBytes)
	if _, err := e.EvaluatePredicateJSON(ctx, make([]byte, limit)); !errors.Is(err, ErrRequestTooLarge) {
		t.Errorf("at the limit: %v", err)
	}
	// One byte less is the module's to answer, and it can't hold that much, so the call traps there.
	if _, err := e.EvaluatePredicateJSON(ctx, make([]byte, limit-1)); !errors.Is(err, ErrTrapped) {
		t.Errorf("just under the limit: %v", err)
	}
	if err := e.Close(ctx); err != nil {
		t.Fatal(err)
	}
	if _, err := e.EvaluatePredicateJSON(ctx, make([]byte, limit)); !errors.Is(err, ErrEngineClosed) || errors.Is(err, ErrRequestTooLarge) {
		t.Errorf("after Close: %v", err)
	}
}
