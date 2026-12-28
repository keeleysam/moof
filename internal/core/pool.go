/*
Package core runs the Rust library, a WebAssembly module that wasm2go has translated to Go. It holds the module, the pool of its instances, and the one pool that a whole program shares.
*/
package core

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"runtime"
	"sync"
	"sync/atomic"

	"github.com/keeleysam/moof/internal/core/module"
)

// MemoryLimitPages caps the memory of one instance of the module at 1 GiB (64 KiB pages).
const MemoryLimitPages = 16384

// maxDefaultInstances caps DefaultInstances.
const maxDefaultInstances = 8

// DefaultInstances is how many instances a pool has if nothing else is said: the number of processors, and at most 8.
func DefaultInstances() int { return min(runtime.NumCPU(), maxDefaultInstances) }

// Caller is how a package that calls the module names itself in its errors, and the sentinels that it has for what can go wrong with a call.
type Caller struct {
	Name string
	// ErrClosed is for a call on a pool that is closed, ErrTrapped for one that broke its instance, and ErrTooLarge for a request that no instance can hold.
	ErrClosed, ErrTrapped, ErrTooLarge error
}

var shared struct {
	pool atomic.Pointer[Pool]
	// making is held while the pool is made.
	making sync.Mutex
}

// Shared returns the pool that the whole program shares, which is never closed. The first call makes it, or fails, and then the next call tries again.
func Shared(c *Caller) (*Pool, error) {
	if p := shared.pool.Load(); p != nil {
		return p, nil
	}
	shared.making.Lock()
	defer shared.making.Unlock()
	if p := shared.pool.Load(); p != nil {
		return p, nil
	}
	p, err := NewPool(context.Background(), c, DefaultInstances(), MemoryLimitPages)
	if err != nil {
		return nil, err
	}
	shared.pool.Store(p)
	return p, nil
}

// keepBytes is the most memory an instance may have and be used again. WebAssembly memory never shrinks, so one large call would otherwise hold its memory for good.
const keepBytes = 256 << 20

/*
Pool holds the instances of the module, which each make one call at a time. Making one is quick, and one that is dropped is the garbage collector's.

A call takes a slot, then an idle instance, or makes one if none is idle. As it holds a slot while it has an instance, and puts the instance back before it gives up the slot, there are never more instances than slots. The one used last is taken first: it is warm and remembers the most predicates.

Locking: mu only guards idle, and nothing is called while it is held. A slot is held for the length of a call, and its holder waits for no other lock. An NSPredicate's decoding lock is taken before a slot, never after.
*/
type Pool struct {
	// Slots holds a token for each running call.
	Slots chan struct{}
	// closing is closed when the pool starts to close, which turns away the calls that wait for a slot.
	closing   chan struct{}
	closeOnce sync.Once
	// closed is closed when the last call has ended after that.
	closed chan struct{}
	// KeepBytes is the constant keepBytes, except in a test.
	KeepBytes uint32
	// LimitBytes is all the memory that an instance may have.
	LimitBytes uint64
	// Made and Dropped count the instances, for the tests.
	Made, Dropped atomic.Int64
	// OnCall is nil, except in a test, which has it run for each call.
	OnCall func()

	mu sync.Mutex
	// Idle are the instances that no call has.
	Idle []*Instance
}

// NewPool starts the first instance.
func NewPool(ctx context.Context, c *Caller, instances int, limitPages uint32) (*Pool, error) {
	if err := ctx.Err(); err != nil {
		return nil, fmt.Errorf("%s: %w", c.Name, err)
	}
	p := &Pool{Slots: make(chan struct{}, instances), closing: make(chan struct{}), closed: make(chan struct{}), KeepBytes: keepBytes, LimitBytes: uint64(limitPages) << 16}
	p.Idle = append(p.Idle, p.instantiate())
	return p, nil
}

func (p *Pool) instantiate() *Instance {
	p.Made.Add(1)
	m := module.New()
	m.MaxPages = int64(p.LimitBytes >> 16)
	return &Instance{Module: m}
}

// isClosing is whether close has been called.
func (p *Pool) isClosing() bool {
	select {
	case <-p.closing:
		return true
	default:
		return false
	}
}

// Acquire waits for a slot, until the context is done at most, and gives an instance that the caller passes to Release or discards.
func (p *Pool) Acquire(ctx context.Context, c *Caller) (*Instance, error) {
	if err := ctx.Err(); err != nil {
		return nil, fmt.Errorf("%s: %w", c.Name, err)
	}
	select {
	case p.Slots <- struct{}{}:
	case <-p.closing:
		return nil, c.ErrClosed
	case <-ctx.Done():
		return nil, fmt.Errorf("%s: waiting for the engine: %w", c.Name, ctx.Err())
	}
	// Once close has begun it takes every slot before it is closed, so a pool that isn't closing here stays open for as long as this slot is held.
	if p.isClosing() {
		<-p.Slots
		return nil, c.ErrClosed
	}
	// The context may have ended during the wait, and a call made with it would cost the pool the instance.
	if err := ctx.Err(); err != nil {
		<-p.Slots
		return nil, fmt.Errorf("%s: waiting for the engine: %w", c.Name, err)
	}
	p.mu.Lock()
	var in *Instance
	if last := len(p.Idle) - 1; last >= 0 {
		in, p.Idle[last] = p.Idle[last], nil
		p.Idle = p.Idle[:last]
	}
	p.mu.Unlock()
	if in != nil {
		return in, nil
	}
	return p.instantiate(), nil
}

// Release puts back an instance that can be used again.
func (p *Pool) Release(in *Instance) {
	p.mu.Lock()
	p.Idle = append(p.Idle, in)
	p.mu.Unlock()
	<-p.Slots
}

func (p *Pool) discard() {
	p.Dropped.Add(1)
	<-p.Slots
}

// Call makes one call on any instance. c.ErrTrapped is the error of a call that broke its instance, which is then discarded.
func (p *Pool) Call(ctx context.Context, c *Caller, fn string, requests ...string) ([]byte, error) {
	// A closed engine promises c.ErrClosed for every call after it, whatever its size.
	if p.isClosing() {
		return nil, c.ErrClosed
	}
	// Such a request can't be written into any instance, and the failure would look like the core's.
	for _, request := range requests {
		if uint64(len(request)) >= p.LimitBytes {
			return nil, fmt.Errorf("%w: %d bytes, and an instance has at most %d", c.ErrTooLarge, len(request), p.LimitBytes)
		}
	}
	if p.OnCall != nil {
		p.OnCall()
	}
	in, err := p.Acquire(ctx, c)
	if err != nil {
		return nil, err
	}
	out, err := in.Call(ctx, fn, requests...)
	/*
		A failed call leaves its instance in an unknown state: a Rust panic is a trap (panic=abort), which is a panic in Go too, and a done context stops the module where it is.

		An instance whose context is done is discarded even after a success. The module is told to stop from another goroutine, which may have seen the context end just before the call did, and it then stops at every call after that.
	*/
	stopped := ctx.Err()
	if err != nil || stopped != nil || uint64(len(*in.Module.Xmemory().Slice())) > uint64(p.KeepBytes) {
		p.discard()
	} else {
		p.Release(in)
	}
	switch {
	case err == nil:
		return out, nil
	case stopped != nil:
		return nil, fmt.Errorf("%s: %s stopped: %w", c.Name, fn, stopped)
	default:
		return nil, fmt.Errorf("%w: %s: %w", c.ErrTrapped, fn, err)
	}
}

/*
Close turns away new calls and waits for the running ones until its context is done, then returns the context's error. The rest happens when the last call has ended, whether or not a close still waits for it. The first close starts it, and each one waits under its own context.
*/
func (p *Pool) Close(ctx context.Context, c *Caller) error {
	p.closeOnce.Do(func() {
		close(p.closing)
		// With no call running it is done here, so that a context that is done already doesn't matter.
		for taken := range cap(p.Slots) {
			select {
			case p.Slots <- struct{}{}:
			default:
				go func() {
					for range cap(p.Slots) - taken {
						p.Slots <- struct{}{}
					}
					p.shutdown()
				}()
				return
			}
		}
		p.shutdown()
	})
	select {
	case <-p.closed:
		return nil
	default:
	}
	select {
	case <-p.closed:
		return nil
	case <-ctx.Done():
		return fmt.Errorf("%s: waiting for the running calls to end: %w", c.Name, ctx.Err())
	}
}

// shutdown drops every instance. The caller holds every slot, for good.
func (p *Pool) shutdown() {
	p.Dropped.Add(int64(len(p.Idle)))
	p.Idle = nil
	close(p.closed)
}

// Instance is one copy of the module, used by one call at a time.
type Instance struct{ Module *module.Module }

// Call writes the requests (none, one, or an op and its request) into the module, calls fn and copies the response out. After an error the instance can't be used again.
func (in *Instance) Call(ctx context.Context, fn string, requests ...string) (out []byte, err error) {
	// A trap is a panic, and so is a call that is stopped.
	defer func() {
		if r := recover(); r != nil {
			out, err = nil, fmt.Errorf("%v", r)
		}
	}()
	m := in.Module
	var args [4]int32
	for i, request := range requests {
		at := m.Xalloc(int32(len(request)))
		copy((*m.Xmemory().Slice())[uint32(at):], request)
		args[2*i], args[2*i+1] = at, int32(len(request))
	}
	// Only fn can take long. The rest isn't stopped by the context, so that an answer that is there isn't lost.
	stop := m.InterruptOn(ctx)
	defer stop()
	var res int64
	switch fn {
	case "call":
		res = m.Xcall(args[0], args[1], args[2], args[3])
	case "evaluate":
		res = m.Xevaluate(args[0], args[1])
	case "parse":
		res = m.Xparse(args[0], args[1])
	case "releases":
		res = m.Xreleases()
	default:
		return nil, errors.New("the module has no " + fn)
	}
	stop()
	ptr, n := uint32(uint64(res)>>32), uint32(res)
	out = bytes.Clone((*m.Xmemory().Slice())[ptr:][:n])
	for i := range requests {
		m.Xdealloc(args[2*i], args[2*i+1])
	}
	m.Xdealloc(int32(ptr), int32(n))
	return out, nil
}
