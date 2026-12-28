package foundation

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"sync/atomic"
	"time"

	"github.com/keeleysam/moof/internal/core"
)

// caller is how this package is named in the errors of the module's calls.
var caller = &core.Caller{Name: "foundation", ErrClosed: ErrEngineClosed, ErrTrapped: ErrTrapped, ErrTooLarge: ErrRequestTooLarge}

/*
Engine runs predicates. It is safe for concurrent use, and one Engine is meant to be kept and shared by a whole program: it remembers the predicates that it has seen. SharedEngine is one that is there already, and NewEngine is for other settings, or for an engine that can be closed.

An Engine has a pool of module instances, each of which makes one call at a time. They are made when calls need them, up to the limit of WithInstances, and a call beyond that waits for one. An instance's memory never shrinks, so one that has more than 256 MiB after a call is closed, and another is made when it is needed.

A single instance can use up to 1 GiB, and about as much again for a moment while its memory grows, because growing copies it. So with n instances the worst case is n times that while they all make very large calls, and n times 256 MiB between calls. An instance that only makes small calls has a few MiB. Use WithInstances to lower the worst case. A request of 1 GiB or more is refused with ErrRequestTooLarge.

Every call honors its context. A call whose context is done before it starts, or while it waits for an instance, returns the context's error. A call whose context is done while it runs is stopped, returns an error wrapping the context's error, and its instance is replaced. The library itself has no time limit, and CONTAINS, LIKE and MATCHES can take time proportional to the pattern's length times the string's, so a deadline is how to bound a call on untrusted input.
*/
type Engine struct {
	pool *core.Pool
	// shared is whether it is SharedEngine's, which Close leaves open.
	shared bool
}

// EngineOption is an option of NewEngine.
type EngineOption func(*engineConfig)

type engineConfig struct {
	instances int
}

// WithInstances sets how many module instances an Engine may have, which is how many calls it can make at the same time. The default is the number of processors, and at most 8.
func WithInstances(n int) EngineOption {
	return func(c *engineConfig) { c.instances = n }
}

// NewEngine makes an engine with its first instance. Close the Engine when it is no longer needed.
func NewEngine(ctx context.Context, opts ...EngineOption) (*Engine, error) {
	return newEngine(ctx, core.MemoryLimitPages, opts...)
}

var shared struct {
	engine atomic.Pointer[Engine]
}

/*
SharedEngine returns the engine that the functions and methods without an Engine use, with the default settings. The first call makes it, or fails as NewEngine does, and then the next call tries again.

It is for the whole program, so its Close does nothing.
*/
func SharedEngine() (*Engine, error) {
	if e := shared.engine.Load(); e != nil {
		return e, nil
	}
	pool, err := core.Shared(caller)
	if err != nil {
		return nil, err
	}
	// Two first calls can both get here, and one of the two engines over the same pool is kept.
	shared.engine.CompareAndSwap(nil, &Engine{pool: pool, shared: true})
	return shared.engine.Load(), nil
}

// newEngine is NewEngine with the memory cap as a parameter, so tests can make the module trap.
func newEngine(ctx context.Context, limitPages uint32, opts ...EngineOption) (*Engine, error) {
	config := engineConfig{instances: core.DefaultInstances()}
	for _, opt := range opts {
		opt(&config)
	}
	if config.instances < 1 {
		return nil, fmt.Errorf("foundation: an engine needs at least 1 instance, not %d", config.instances)
	}
	pool, err := core.NewPool(ctx, caller, config.instances, limitPages)
	if err != nil {
		return nil, err
	}
	return &Engine{pool: pool}, nil
}

/*
Close releases the module and its instances. From then on calls return ErrEngineClosed, those that wait for an instance included. Compiled predicates stay usable with another Engine.

Close waits for the running calls to end, until ctx is done at most, and then returns an error wrapping the context's. It doesn't stop those calls: their own contexts do. The Engine still finishes closing by itself when the last of them ends, so there is no need to call Close again, but a call that never ends keeps its memory.

Running calls are calls of the core. A batch that is sent in several of them, or a call that has to send a predicate again, and still has some to make when Close starts gets ErrEngineClosed.

Close can be called more than once, also at the same time. Each call waits under its own context, and returns nil once everything is released.

On the engine of SharedEngine it does nothing and returns nil.
*/
func (e *Engine) Close(ctx context.Context) error {
	if e.shared {
		return nil
	}
	return e.pool.Close(ctx, caller)
}

// ParsePredicateJSON takes a request as spec/foundation/wire.md describes it and returns the response text. The request is passed through untouched.
func (e *Engine) ParsePredicateJSON(ctx context.Context, request []byte) ([]byte, error) {
	return e.pool.Call(ctx, caller, "parse", string(request))
}

// EvaluatePredicateJSON is ParsePredicateJSON for evaluation. A request without `now` has no clock to fall back on inside the module, so callers that build requests by hand should include it, and `random` for one that calls random() or randomn:.
func (e *Engine) EvaluatePredicateJSON(ctx context.Context, request []byte) ([]byte, error) {
	return e.pool.Call(ctx, caller, "evaluate", string(request))
}

// CallJSON is the raw layer of compiled predicates, regular expressions and strings: it makes the call op names with a request as spec/foundation/wire.md describes it ("Calls on compiled predicates") and returns the response text. An evaluating call whose predicate calls now() needs `now`, and one that calls random() or randomn: needs `random`, as with EvaluatePredicateJSON.
func (e *Engine) CallJSON(ctx context.Context, op string, request []byte) ([]byte, error) {
	return e.pool.Call(ctx, caller, "call", op, string(request))
}

// ReleasesJSON returns the releases response text.
func (e *Engine) ReleasesJSON(ctx context.Context) ([]byte, error) {
	return e.pool.Call(ctx, caller, "releases")
}

// PredicateOptions are the inputs of Engine.EvaluatePredicate and Engine.ParsePredicate beyond the format.
type PredicateOptions struct {
	// Arguments fill %K (use KeyPath) and %@ and the other placeholders, in order.
	Arguments []any
	// Object is what key paths are read from.
	Object any
	// Variables are the values of $name.
	Variables map[string]any
	// Release is the macOS release to behave as, by name, build or version. Empty means the default.
	Release string
	// Now is what now() returns. The zero value means time.Now().
	Now time.Time
	// Random is the seed of random() and randomn:, such as Seed(42), with which they give the same numbers each time. Nil means a new one for each call.
	Random *uint64
}

// Warning is a note about how a predicate was evaluated.
type Warning struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

// PredicateResult is the outcome of an evaluation. Error is set when the predicate couldn't be parsed or evaluated, and then Value is false, so look at Error first.
type PredicateResult struct {
	Value    bool
	Error    *Error
	Warnings []Warning
	Release  string
}

// PredicateParseResult is the outcome of ParsePredicate. Warnings are those that a predicate compiled from the format has, such as bare-word.
type PredicateParseResult struct {
	OK       bool
	Error    *Error
	Warnings []Warning
}

// Release is one recorded macOS release.
type Release struct {
	Name             string `json:"name"`
	MacOS            string `json:"macos"`
	Build            string `json:"build"`
	Channel          string `json:"channel"`
	SDK              string `json:"sdk"`
	DeploymentTarget string `json:"deployment_target"`
	Arch             string `json:"arch"`
	Default          bool   `json:"default"`
}

func buildRequest(format string, opts PredicateOptions, evaluate bool) (string, error) {
	var b strings.Builder
	if err := writeFormat(&b, format, opts.Arguments); err != nil {
		return "", err
	}
	if evaluate {
		if err := writeObject(&b, opts.Object); err != nil {
			return "", err
		}
		if opts.Variables != nil {
			if err := writeVariables(&b, opts.Variables); err != nil {
				return "", err
			}
		}
		if err := writeRelease(&b, opts.Release); err != nil {
			return "", err
		}
		if err := writeNow(&b, opts.Now); err != nil {
			return "", err
		}
	}
	b.WriteByte('}')
	return b.String(), nil
}

// writeFormat starts a request with its format and arguments. The other members that follow each start with a comma.
func writeFormat(b *strings.Builder, format string, arguments []any) error {
	b.WriteString(`{"format":`)
	if err := writeString(b, format); err != nil {
		return within("format", err)
	}
	if arguments != nil {
		b.WriteString(`,"arguments":`)
		return encodeArguments(b, arguments)
	}
	return nil
}

func writeRelease(b *strings.Builder, release string) error {
	if release == "" {
		return nil
	}
	b.WriteString(`,"release":`)
	return within("release", writeString(b, release))
}

func writeObject(b *strings.Builder, object any) error {
	if object == nil {
		return nil
	}
	b.WriteString(`,"object":`)
	return within("object", encode(b, object))
}

func writeVariables(b *strings.Builder, variables map[string]any) error {
	b.WriteString(`,"variables":`)
	// Each value is at the top, at depth 0, so what holds them is one less.
	return within("variables", writeMembers(b, variables, -1))
}

// writeNow writes now, or the current time if it is zero, since the module has no clock.
func writeNow(b *strings.Builder, now time.Time) error {
	if now.IsZero() {
		now = time.Now()
	}
	now = now.UTC()
	if y := now.Year(); y < 0 || y > 9999 {
		return fmt.Errorf("foundation: now year %d is outside 0000-9999", y)
	}
	b.WriteString(`,"now":"` + now.Format("2006-01-02T15:04:05.999999999Z") + `"`)
	return nil
}

// evalResponse is the response to one evaluation, or the error that a batch has instead of its results.
type evalResponse struct {
	Result   bool      `json:"result"`
	Error    *Error    `json:"error"`
	Warnings []Warning `json:"warnings"`
	Release  string    `json:"release"`
}

func (r evalResponse) result() PredicateResult {
	return PredicateResult{Value: r.Result, Error: r.Error, Warnings: r.Warnings, Release: r.Release}
}

// unmarshal reads a response.
func unmarshal(response []byte, v any) error {
	if err := json.Unmarshal(response, v); err != nil {
		return fmt.Errorf("foundation: unreadable response: %w", err)
	}
	return nil
}

// EvaluatePredicate parses and evaluates a predicate format. A predicate that is wrong comes back as PredicateResult.Error with a nil error; error is for what the library can't answer, such as a value Go can't encode or a failed module call.
func (e *Engine) EvaluatePredicate(ctx context.Context, format string, opts PredicateOptions) (PredicateResult, error) {
	req, err := buildRequest(format, opts, true)
	if err != nil {
		return PredicateResult{}, err
	}
	seed := seedFrom(opts.Random)
	// A format that says random is sent a seed at once, which does no harm if it turns out not to need one.
	if saysRandom(format) {
		seed.need()
	}
	send := func() (evalResponse, error) {
		var resp evalResponse
		sent := req
		if seed.set {
			// the seed goes before the brace that ends the request
			sent = req[:len(req)-1] + seed.member(0) + "}"
		}
		out, err := e.pool.Call(ctx, caller, "evaluate", sent)
		if err == nil {
			err = unmarshal(out, &resp)
		}
		return resp, err
	}
	resp, err := send()
	if err == nil && !seed.set && unseeded(resp.Error) {
		seed.need()
		resp, err = send()
	}
	if err != nil {
		return PredicateResult{}, err
	}
	return resp.result(), nil
}

// ParsePredicate checks that a format parses, with PredicateOptions.Arguments for its placeholders. The other options are ignored.
func (e *Engine) ParsePredicate(ctx context.Context, format string, opts PredicateOptions) (PredicateParseResult, error) {
	req, err := buildRequest(format, opts, false)
	if err != nil {
		return PredicateParseResult{}, err
	}
	out, err := e.pool.Call(ctx, caller, "parse", req)
	if err != nil {
		return PredicateParseResult{}, err
	}
	var resp struct {
		Error    *Error    `json:"error"`
		Warnings []Warning `json:"warnings"`
	}
	if err := unmarshal(out, &resp); err != nil {
		return PredicateParseResult{}, err
	}
	return PredicateParseResult{OK: resp.Error == nil, Error: resp.Error, Warnings: resp.Warnings}, nil
}

// Releases lists the recorded releases, oldest first.
func (e *Engine) Releases(ctx context.Context) ([]Release, error) {
	out, err := e.ReleasesJSON(ctx)
	if err != nil {
		return nil, err
	}
	var rs []Release
	if err := unmarshal(out, &rs); err != nil {
		return nil, err
	}
	return rs, nil
}
