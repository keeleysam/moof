package foundation

import (
	"context"
	"fmt"
	"math"
	"slices"
	"strings"
	"testing"
)

func truths(t *testing.T, results []PredicateResult, err error) []bool {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
	values := make([]bool, len(results))
	for i, r := range results {
		if r.Error != nil {
			t.Fatal(i, r.Error)
		}
		values[i] = r.Value
	}
	return values
}

// randomn:(2) == 0 is true for about half of all seeds, so what many of them give tells two seeds apart.
func coin(t *testing.T, e *Engine) *NSPredicate {
	t.Helper()
	p, err := e.PredicateWithFormat(context.Background(), "randomn:(2) == 0", nil)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

func TestRandomWithSeed(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	for format, expected := range map[string]bool{"randomn:(1000) == 718": true, "random() == 0.5665615750476718": true, "randomn:(1000) == 719": false} {
		p, err := e.PredicateWithFormat(ctx, format, nil)
		if err != nil {
			t.Fatal(err)
		}
		opts := EvalOptions{Random: Seed(1)}
		one, err := e.EvaluateWithObject(ctx, p, nil, opts)
		if err != nil {
			t.Fatal(err)
		}
		shot, err := e.EvaluatePredicate(ctx, format, PredicateOptions{Random: Seed(1)})
		if err != nil || shot.Error != nil {
			t.Fatal(err, shot.Error)
		}
		many, err := e.EvaluateMany(ctx, p, []any{nil}, opts)
		all, errAll := e.EvaluateAll(ctx, []*NSPredicate{p}, nil, opts)
		got := []bool{one, shot.Value, truths(t, many, err)[0], truths(t, all, errAll)[0]}
		if !slices.Equal(got, []bool{expected, expected, expected, expected}) {
			t.Error(format, got)
		}
	}
	x, err := e.ExpressionWithFormat(ctx, "random()", nil)
	if err != nil {
		t.Fatal(err)
	}
	if v, err := e.ExpressionValueWithObject(ctx, x, nil, EvalOptions{Random: Seed(1)}); err != nil || v != 0.5665615750476718 {
		t.Error(v, err)
	}
	if v, err := e.ExpressionValueWithObject(ctx, x, nil, EvalOptions{}); err != nil || v == 0.5665615750476718 {
		t.Error(v, err)
	}
}

func TestRandomWithoutSeedDiffers(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	none := make([]any, 200)
	calls := map[string]func() []bool{
		"one by one": func() []bool {
			p := coin(t, e)
			values := make([]bool, len(none))
			for i := range values {
				v, err := e.EvaluateWithObject(ctx, p, nil, EvalOptions{})
				if err != nil {
					t.Fatal(err)
				}
				values[i] = v
			}
			return values
		},
		"one-shot": func() []bool {
			values := make([]bool, len(none))
			for i := range values {
				r, err := e.EvaluatePredicate(ctx, "randomn:(2) == 0", PredicateOptions{})
				if err != nil || r.Error != nil {
					t.Fatal(err, r.Error)
				}
				values[i] = r.Value
			}
			return values
		},
		"many": func() []bool {
			r, err := e.EvaluateMany(ctx, coin(t, e), none, EvalOptions{})
			return truths(t, r, err)
		},
		"all": func() []bool {
			ps := make([]*NSPredicate, len(none))
			for i := range ps {
				ps[i] = coin(t, e)
			}
			r, err := e.EvaluateAll(ctx, ps, nil, EvalOptions{})
			return truths(t, r, err)
		},
	}
	for name, call := range calls {
		first := call()
		if !slices.Contains(first, true) || !slices.Contains(first, false) || slices.Equal(first, call()) {
			t.Error(name)
		}
	}
}

func TestRandomInBatches(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	p := coin(t, e)
	for _, seed := range []uint64{0, 5, math.MaxUint64 - 100, math.MaxUint64} {
		many, err := e.EvaluateMany(ctx, p, make([]any, 200), EvalOptions{Random: Seed(seed)})
		for i, got := range truths(t, many, err) {
			one, err := e.EvaluateWithObject(ctx, p, nil, EvalOptions{Random: Seed(seed + uint64(i))})
			if err != nil || one != got {
				t.Fatal(seed, i, one, got, err)
			}
		}
	}
	opts := EvalOptions{Random: Seed(9)}
	n := chunkItems + 1000
	r, err := e.EvaluateMany(ctx, p, make([]any, n), opts)
	whole := truths(t, r, err)
	// a batch that is split by the size of its items and not by their number
	large := []any{map[string]any{"text": strings.Repeat("x", chunkBytes*2/3)}}
	r, err = e.EvaluateMany(ctx, p, slices.Repeat(large, 5), opts)
	if !slices.Equal(truths(t, r, err), whole[:5]) {
		t.Error("split by size")
	}
	r, err = e.EvaluateMany(ctx, p, make([]any, 100), EvalOptions{Random: Seed(9 + chunkItems)})
	if !slices.Equal(truths(t, r, err), whole[chunkItems:chunkItems+100]) {
		t.Error("the second chunk")
	}
	ps := slices.Repeat([]*NSPredicate{p}, n)
	r, err = e.EvaluateAll(ctx, ps, nil, opts)
	if !slices.Equal(truths(t, r, err), whole) {
		t.Error("evaluate all")
	}
}

func TestRandomOfForgottenPredicates(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	ps := make([]*NSPredicate, 40)
	for i := range ps {
		p, err := e.PredicateWithFormat(ctx, fmt.Sprintf("randomn:(2) == 0 AND %d == %d", i, i), nil)
		if err != nil {
			t.Fatal(err)
		}
		ps[i] = p
	}
	r, err := e.EvaluateAll(ctx, ps, nil, EvalOptions{Random: Seed(3)})
	expected := truths(t, r, err)
	// another engine remembers none of them, and then half of them
	for _, some := range []bool{false, true} {
		other := testEngine(t)
		for i := 1; some && i < len(ps); i += 2 {
			if _, err := other.EvaluateWithObject(ctx, ps[i], nil, EvalOptions{}); err != nil {
				t.Fatal(err)
			}
		}
		r, err := other.EvaluateAll(ctx, ps, nil, EvalOptions{Random: Seed(3)})
		if !slices.Equal(truths(t, r, err), expected) {
			t.Error("half of them remembered:", some)
		}
	}
}

func TestRandomPlaceOfAPredicateThatCantBeCompiled(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	p := coin(t, e)
	nothing := CompoundPredicateWithType(NSNotPredicateType, nil).Base()
	opts := EvalOptions{Random: Seed(7)}
	for _, count := range []int{2, 200, chunkItems + 1000} {
		r, err := e.EvaluateMany(ctx, p, make([]any, count+1), opts)
		expected := truths(t, r, err)[1:]
		r, err = e.EvaluateAll(ctx, append([]*NSPredicate{nothing}, slices.Repeat([]*NSPredicate{p}, count)...), nil, opts)
		if err != nil || r[0].Error == nil {
			t.Fatal(err, r[0])
		}
		if !slices.Equal(truths(t, r[1:], err), expected) {
			t.Error(count)
		}
	}
	// and among ones that the engine has never had
	ps := []*NSPredicate{p}
	for i := range 40 {
		made, err := e.PredicateWithFormat(ctx, fmt.Sprintf("randomn:(2) == 0 AND %d == %d", i, i), nil)
		if err != nil {
			t.Fatal(err)
		}
		ps = append(ps, made)
	}
	r, err := e.EvaluateAll(ctx, ps, nil, opts)
	expected := truths(t, r, err)[1:]
	ps[0] = nothing
	r, err = testEngine(t).EvaluateAll(ctx, ps, nil, opts)
	if err != nil || !slices.Equal(truths(t, r[1:], err), expected) {
		t.Error("forgotten", err)
	}
}

func TestRandomEvaluatesOnce(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	count := 0
	e.pool.OnCall = func() { count++ }
	calls := func(f func() error) int {
		t.Helper()
		before := count
		if err := f(); err != nil {
			t.Fatal(err)
		}
		return count - before
	}
	for _, format := range []string{"1 == 1", "random() < 2", "RanDomn:(1) == 0 OR randomn:(1) == 0"} {
		n := calls(func() error {
			_, err := e.EvaluatePredicate(ctx, format, PredicateOptions{})
			return err
		})
		if n != 1 {
			t.Error(format, n)
		}
	}
	x, err := e.ExpressionWithFormat(ctx, "random()", nil)
	if err != nil {
		t.Fatal(err)
	}
	value := func() error {
		_, err := e.ExpressionValueWithObject(ctx, x, nil, EvalOptions{})
		return err
	}
	calls(value)
	// the view of the expression is read first, which the calls above have had too
	if first, second := calls(value), calls(value); first != second || second != 1 {
		t.Error(first, second)
	}
}
