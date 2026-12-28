package core

import (
	"errors"
	"sync"
	"testing"
)

// Every package that asks has the same pool, however many ask at once.
func TestThereIsOneSharedPool(t *testing.T) {
	const goroutines = 16
	pools := make([]*Pool, goroutines)
	var wg sync.WaitGroup
	for i := range goroutines {
		wg.Go(func() {
			c := &Caller{Name: "test", ErrClosed: errors.New("closed"), ErrTrapped: errors.New("trapped"), ErrTooLarge: errors.New("too large")}
			pools[i], _ = Shared(c)
		})
	}
	wg.Wait()
	for i, p := range pools {
		if p == nil || p != pools[0] {
			t.Fatalf("goroutine %d has the pool %p, not %p", i, p, pools[0])
		}
	}
}
