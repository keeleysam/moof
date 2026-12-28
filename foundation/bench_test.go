package foundation

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"strconv"
	"sync"
	"sync/atomic"
	"testing"
)

/*
BenchmarkCases is the Go half of tools/bench/run.sh, over the cases of tools/bench/cases.json, which it names by their place there. The batch benchmark's operation is a whole batch of 100 objects.

	go test -run '^$' -bench . ./...
*/
func BenchmarkCases(b *testing.B) {
	const threads, batch = 8, 100
	text, err := os.ReadFile("../tools/bench/cases.json")
	if err != nil {
		b.Fatal(err)
	}
	var cases []struct {
		Format string
		Object any
	}
	decoder := json.NewDecoder(bytes.NewReader(text))
	decoder.UseNumber()
	if err := decoder.Decode(&cases); err != nil {
		b.Fatal(err)
	}
	ctx := context.Background()
	e, err := NewEngine(ctx, WithInstances(threads))
	if err != nil {
		b.Fatal(err)
	}
	defer e.Close(ctx)
	for n, c := range cases {
		p, err := e.PredicateWithFormat(ctx, c.Format, nil)
		if err != nil {
			b.Fatal(err)
		}
		objects := make([]any, batch)
		for i := range objects {
			objects[i] = c.Object
		}
		compiled := func(b *testing.B) {
			if ok, err := e.EvaluateWithObject(ctx, p, c.Object, EvalOptions{}); !ok || err != nil {
				b.Error(ok, err)
			}
		}
		b.Run(strconv.Itoa(n)+"/oneshot", func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				if r, err := e.EvaluatePredicate(ctx, c.Format, PredicateOptions{Object: c.Object}); !r.Value || err != nil {
					b.Fatal(r, err)
				}
			}
		})
		b.Run(strconv.Itoa(n)+"/compiled", func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				compiled(b)
			}
		})
		b.Run(strconv.Itoa(n)+"/many", func(b *testing.B) {
			for b.Loop() {
				rs, err := e.EvaluateMany(ctx, p, objects, EvalOptions{})
				if err != nil || len(rs) != batch || !rs[batch-1].Value {
					b.Fatal(err)
				}
			}
		})
		// An operation here is one call by any of the goroutines, so ns/op is the time between answers.
		b.Run(strconv.Itoa(n)+"/together", func(b *testing.B) {
			var taken atomic.Int64
			var wg sync.WaitGroup
			for range threads {
				wg.Go(func() {
					for taken.Add(1) <= int64(b.N) {
						compiled(b)
					}
				})
			}
			wg.Wait()
		})
	}
}
