package foundation

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
	"sync/atomic"
	"time"
	"unicode/utf8"
)

const (
	// A batch is sent in chunks that each end at this many bytes of items or this many items, whichever comes first. What every chunk repeats doesn't count, since that would leave a large object or variable no room for more than an item at a time.
	chunkBytes = 1 << 20
	chunkItems = 4096
	// encodingVersion is the version of the encoding's layout that this library writes, and the latest it reads.
	encodingVersion = 1
	// maxRememberedBytes is the longest encoding that the core remembers. A longer one is sent each time.
	maxRememberedBytes = 1 << 20
)

/*
NSPredicate is a parsed predicate and the macOS release it behaves as. PredicateWithFormat makes one, to be kept and evaluated many times, which is faster than Engine.EvaluatePredicate.

It can be a comparison or a compound of predicates, which Subclass tells, as *NSComparisonPredicate and *NSCompoundPredicate. One made from parts, such as by AndPredicateWithSubpredicates, is compiled when that is first needed. Until then Equal and Hash go by the parts, and MarshalJSON, IsEqual and the calls that evaluate return what is wrong with it, while Release, Warnings and CanonicalFormat return an empty value.

Its methods use SharedEngine. An Engine has methods of the same names that take the predicate, a context and options.

It never changes, is safe for concurrent use, and works with any Engine. Use it as a *NSPredicate and don't copy the value. The methods of a nil pointer and of the zero value return ErrZeroPredicate, or an empty value if they return no error.

It marshals to JSON and to bytes, both the same encoding, which every binding of the library reads. The encoding has the release in it, so a stored predicate goes on answering as it did. Marshal it through a pointer: encoding/json writes an NSPredicate held by value as {}.

Unmarshalling the encoding of a later version of the layout is an *Error, ErrCompiledTooNew. The rest of what a predicate was unmarshalled from is checked by the first call that evaluates it or makes another predicate of it. If it isn't one that the library could have written, that call and every later one return the *Error, such as ErrCompiledInvalid. Until then the other methods answer from what the encoding says of itself, and Warnings returns none.
*/
type NSPredicate struct {
	state atomic.Pointer[predicate]
	// parts is what it is made of, which one from a format or an encoding has once it has been read.
	parts atomic.Pointer[node]
}

// predicate is what an NSPredicate holds. It is replaced as a whole when an unmarshalled one has been decoded, and never changed.
type predicate struct {
	encoding string
	release  string
	warnings []Warning
	derived  derived
	hash     uint64
	// built is whether it has no format, and then asked is the release that it was asked for.
	built bool
	asked string
	// differs are the text-differs of the predicate that one without a format was made from, which the library can't say of it.
	differs []Warning

	// decoding is the lock for decoding an unmarshalled predicate, or compiling one made from parts (whose encoding is empty until then), and nil once that is done. It is a channel so that waiting for it can end with a context.
	decoding chan struct{}
	// err is the error found by decoding.
	err *Error

	// random is 1 once an evaluation has asked for a seed, so that the next ones are sent one at once. It is read and written atomically.
	random uint32
}

// derived is the encoding's member of that name.
type derived struct {
	Canonical struct {
		Format    string          `json:"format"`
		Arguments json.RawMessage `json:"arguments"`
		Warnings  []Warning       `json:"warnings"`
	} `json:"canonical"`
	Kind     string `json:"kind"`
	Key      string `json:"key"`
	TreeKey  string `json:"tree_key"`
	AppleKey string `json:"apple_key"`
	// the numbers that equal keys don't tell apart, with nil for one that is equal to all of them
	AppleNumbers []*string `json:"apple_numbers"`
	ID           string    `json:"id"`
}

// newPredicate checks the fields that the methods need.
func newPredicate(encoding, release string, warnings []Warning, d derived) (*predicate, error) {
	if release == "" {
		return nil, errors.New("it has no release")
	}
	for _, key := range []string{d.Key, d.TreeKey, d.AppleKey, d.ID} {
		if len(key) != 64 || strings.Trim(key, "0123456789abcdef") != "" {
			return nil, fmt.Errorf("%q is not a key", key)
		}
	}
	if d.Canonical.Format == "" {
		return nil, errors.New("it has no canonical format")
	}
	if _, err := decodeArguments(d.Canonical.Arguments); err != nil {
		return nil, fmt.Errorf("its canonical format can't be read: %w", err)
	}
	hash, err := strconv.ParseUint(d.Key[:16], 16, 64)
	if err != nil {
		return nil, err
	}
	return &predicate{encoding: encoding, release: release, warnings: warnings, derived: d, hash: hash}, nil
}

// load is the predicate as it is now, or nil if there is none.
func (p *NSPredicate) load() *predicate {
	if p == nil {
		return nil
	}
	return p.state.Load()
}

/*
resolve gives the predicate after decoding it if it was unmarshalled, or compiling it if it was made from parts. A predicate error is remembered as well as a success, and an engine's failure or a done context isn't.

The lock is held during the engine call, so that a predicate shared by many goroutines is decoded once. Another goroutine waits for it only as long as its own context allows.
*/
func (p *NSPredicate) resolve(ctx context.Context, e *Engine) (*predicate, error) {
	for {
		c := p.load()
		switch {
		case c == nil:
			return nil, ErrZeroPredicate
		case c.err != nil:
			return nil, c.err
		case c.decoding == nil:
			return c, nil
		}
		if err := p.decode(ctx, e, c); err != nil {
			return nil, err
		}
	}
}

// decode replaces c, unless another goroutine has done so by the time this one has the lock.
func (p *NSPredicate) decode(ctx context.Context, e *Engine, c *predicate) error {
	select {
	case c.decoding <- struct{}{}:
	case <-ctx.Done():
		return fmt.Errorf("foundation: waiting for the predicate to be decoded: %w", ctx.Err())
	}
	defer func() { <-c.decoding }()
	if p.load() != c {
		return nil
	}
	var decoded *predicate
	var err error
	if c.encoding == "" {
		decoded, err = p.compileParts(ctx, e)
	} else {
		decoded, err = e.predicate(ctx, "decode", `{"compiled":`+c.encoding+`}`)
		// UnmarshalJSON of a class goes by what the encoding says it is.
		if err == nil && decoded.derived.Kind != c.derived.Kind {
			err = &Error{Code: CodeCompiledInvalid, Message: fmt.Sprintf("not an encoding that this library writes: it says that its predicate is a %q, and it is a %q", cut(c.derived.Kind), decoded.derived.Kind), Phase: "request"}
		}
	}
	if err != nil {
		var perr *Error
		if !errors.As(err, &perr) {
			return err
		}
		failed := *c
		failed.decoding, failed.err = nil, perr
		decoded = &failed
	}
	p.state.CompareAndSwap(c, decoded)
	return nil
}

// compileParts compiles a predicate that was made from parts.
func (p *NSPredicate) compileParts(ctx context.Context, e *Engine) (*predicate, error) {
	n := p.parts.Load()
	view, err := viewText(ctx, e, n.self)
	if err != nil {
		return nil, err
	}
	var b strings.Builder
	b.WriteString(`{"view":` + view)
	if err := writeRelease(&b, n.release); err != nil {
		return nil, err
	}
	b.WriteByte('}')
	return e.predicate(ctx, "compile_view", b.String())
}

// encoded is the predicate with an encoding, for which one made from parts is compiled. One that was unmarshalled isn't decoded.
func (p *NSPredicate) encoded() (*predicate, error) {
	c := p.load()
	switch {
	case c == nil:
		return nil, ErrZeroPredicate
	case c.encoding != "":
		return c, nil
	}
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return p.resolve(context.Background(), e)
}

// releaseAskedFor is whether an encoding has no format, and the release that such a one was asked for. It reads only what is before the nodes, and within a string the quotes are escaped, so that is where this is.
func releaseAskedFor(encoding string) (built bool, asked string) {
	head, _, found := strings.Cut(encoding, `,"nodes":`)
	if !found || !strings.HasSuffix(head, `,"source":null`) {
		return false, ""
	}
	var read struct {
		Requested string `json:"requested"`
	}
	if json.Unmarshal([]byte(head+"}"), &read) != nil {
		return false, ""
	}
	return true, read.Requested
}

// remember is the member of a request that has the core remember the predicates it gets the encodings of.
const remember = `,"remember":true`

// reference is what a request has in the place of the encoding, for a predicate that the core remembers.
func (c *predicate) reference() string { return `{"id":"` + c.derived.ID + `"}` }

func (c *predicate) tooLong() bool { return len(c.encoding) > maxRememberedBytes }

// missed is whether an instance didn't know a predicate by its id.
func missed(err *Error) bool { return err != nil && err.Code == CodeCompiledNotCached }

// failure is the error of a call as a whole. An internal error is the engine's failure and not the predicate's.
func failure(err *Error) error {
	if err.Code == CodeInternalError {
		return fmt.Errorf("%w: %s", ErrTrapped, err.Message)
	}
	return err
}

// predicate makes a call that answers with a predicate.
func (e *Engine) predicate(ctx context.Context, op, request string) (*predicate, error) {
	out, err := e.pool.Call(ctx, caller, "call", op, request)
	if err != nil {
		return nil, err
	}
	var resp struct {
		Compiled string    `json:"compiled"`
		Release  string    `json:"release"`
		Warnings []Warning `json:"warnings"`
		Derived  derived   `json:"derived"`
		Error    *Error    `json:"error"`
	}
	if err := unmarshal(out, &resp); err != nil {
		return nil, err
	}
	if resp.Error != nil {
		if len(resp.Warnings) > 0 {
			resp.Error.Warnings = resp.Warnings
		}
		return nil, failure(resp.Error)
	}
	c, err := newPredicate(resp.Compiled, resp.Release, resp.Warnings, resp.Derived)
	if err != nil {
		var perr *Error
		if errors.As(err, &perr) {
			return nil, perr
		}
		return nil, fmt.Errorf("foundation: unreadable response: %w", err)
	}
	c.built, c.asked = releaseAskedFor(c.encoding)
	return c, nil
}

// compiled is predicate for the caller.
func (e *Engine) compiled(ctx context.Context, op, request string) (*NSPredicate, error) {
	c, err := e.predicate(ctx, op, request)
	if err != nil {
		return nil, err
	}
	p := new(NSPredicate)
	p.state.Store(c)
	return p, nil
}

// CompileOption is an option of the Engine's methods that make a predicate.
type CompileOption func(*compileConfig)

type compileConfig struct {
	release string
}

// ForRelease sets the macOS release to behave as, by name, build or version. Empty means the default, the latest stable release.
func ForRelease(name string) CompileOption {
	return func(c *compileConfig) { c.release = name }
}

/*
PredicateWithFormat is predicateWithFormat:, with args for %K (use KeyPath), %@ and the other placeholders in order.

A format that is wrong is an *Error. The predicate behaves as the default release, the latest stable one. Engine.PredicateWithFormat takes another.
*/
func PredicateWithFormat(format string, args ...any) (*NSPredicate, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.PredicateWithFormat(context.Background(), format, args)
}

// PredicateWithValue is predicateWithValue:, which answers value for every object.
func PredicateWithValue(value bool) (*NSPredicate, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.PredicateWithValue(context.Background(), value)
}

// PredicateWithFormat is the function of that name with a context, and with the release of ForRelease. The error is also an *Error if that release doesn't parse the format.
func (e *Engine) PredicateWithFormat(ctx context.Context, format string, args []any, opts ...CompileOption) (*NSPredicate, error) {
	return e.compile(ctx, "compile", format, args, opts)
}

// PredicateWithValue is the function of that name with a context, and with the release of ForRelease.
func (e *Engine) PredicateWithValue(ctx context.Context, value bool, opts ...CompileOption) (*NSPredicate, error) {
	format := "FALSEPREDICATE"
	if value {
		format = "TRUEPREDICATE"
	}
	return e.compile(ctx, "compile", format, nil, opts)
}

// PredicateFromCanonical is PredicateWithFormat for what NSPredicate.CanonicalFormat returned. With ForRelease and the same release it gives the same tree.
func (e *Engine) PredicateFromCanonical(ctx context.Context, format string, args []any, opts ...CompileOption) (*NSPredicate, error) {
	return e.compile(ctx, "compile_canonical", format, args, opts)
}

func (e *Engine) compile(ctx context.Context, op, format string, args []any, opts []CompileOption) (*NSPredicate, error) {
	var config compileConfig
	for _, opt := range opts {
		opt(&config)
	}
	var b strings.Builder
	if err := writeFormat(&b, format, args); err != nil {
		return nil, err
	}
	if err := writeRelease(&b, config.release); err != nil {
		return nil, err
	}
	b.WriteByte('}')
	return e.compiled(ctx, op, b.String())
}

// EvalOptions are the inputs of an evaluation beyond the object. The zero value has none.
type EvalOptions struct {
	// Variables are the values of $name.
	Variables map[string]any
	// Now is what now() returns. The zero value means the current time, which a call reads once, so it is the same for a whole batch.
	Now time.Time
	// Random is the seed of random() and randomn:, such as Seed(42), with which they give the same numbers each time. Nil means a new one for each call. In a batch each object or predicate has numbers of its own.
	Random *uint64
}

// inputs are the members of a request that every evaluation has.
func (o EvalOptions) inputs(b *strings.Builder) error {
	if o.Variables != nil {
		if err := writeVariables(b, o.Variables); err != nil {
			return err
		}
	}
	return writeNow(b, o.Now)
}

/*
EvaluateWithObject is evaluateWithObject:, and with a map evaluateWithObject:substitutionVariables:. If there are several maps, a later one's value of a variable counts.

Where the predicate can't be evaluated, such as where NSPredicate raises an exception, the error is an *Error, which has the warnings. EvaluateDetailed also gives those of an evaluation that succeeds.
*/
func (p *NSPredicate) EvaluateWithObject(object any, substitutionVariables ...map[string]any) (bool, error) {
	e, err := SharedEngine()
	if err != nil {
		return false, err
	}
	var opts EvalOptions
	if len(substitutionVariables) == 1 {
		opts.Variables = substitutionVariables[0]
	} else if len(substitutionVariables) > 1 {
		opts.Variables = map[string]any{}
		for _, variables := range substitutionVariables {
			maps.Copy(opts.Variables, variables)
		}
	}
	return e.EvaluateWithObject(context.Background(), p, object, opts)
}

// EvaluateDetailed is EvaluateWithObject with options, and with the warnings. See Engine.EvaluateDetailed.
func (p *NSPredicate) EvaluateDetailed(object any, opts EvalOptions) (PredicateResult, error) {
	e, err := SharedEngine()
	if err != nil {
		return PredicateResult{}, err
	}
	return e.EvaluateDetailed(context.Background(), p, object, opts)
}

// EvaluateMany is EvaluateDetailed for each object, in fewer calls of the core. See Engine.EvaluateMany.
func (p *NSPredicate) EvaluateMany(objects []any, opts EvalOptions) ([]PredicateResult, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.EvaluateMany(context.Background(), p, objects, opts)
}

// EvaluateWithObject is NSPredicate.EvaluateWithObject with a context and options.
func (e *Engine) EvaluateWithObject(ctx context.Context, p *NSPredicate, object any, opts EvalOptions) (bool, error) {
	r, err := e.EvaluateDetailed(ctx, p, object, opts)
	if err != nil || r.Error == nil {
		return r.Value, err
	}
	if len(r.Warnings) > 0 {
		r.Error.Warnings = r.Warnings
	}
	return false, r.Error
}

// EvaluateDetailed is EvaluateWithObject with the warnings. As with Engine.EvaluatePredicate, what is wrong with the predicate comes back as PredicateResult.Error with a nil error, and error is for what the library can't answer.
func (e *Engine) EvaluateDetailed(ctx context.Context, p *NSPredicate, object any, opts EvalOptions) (PredicateResult, error) {
	c, err := p.resolve(ctx, e)
	if err != nil {
		var perr *Error
		if errors.As(err, &perr) {
			return refused(perr), nil
		}
		return PredicateResult{}, err
	}
	var members strings.Builder
	if err := writeObject(&members, object); err != nil {
		return PredicateResult{}, err
	}
	if err := opts.inputs(&members); err != nil {
		return PredicateResult{}, err
	}
	seed := seedFrom(opts.Random)
	if atomic.LoadUint32(&c.random) == 1 {
		seed.need()
	}
	resp, err := e.evaluate(ctx, "evaluate", c, members.String()+seed.member(0))
	if err == nil && !seed.set && unseeded(resp.Error) {
		atomic.StoreUint32(&c.random, 1)
		seed.need()
		resp, err = e.evaluate(ctx, "evaluate", c, members.String()+seed.member(0))
	}
	if err != nil {
		return PredicateResult{}, err
	}
	if resp.Error != nil && resp.Error.Code == CodeInternalError {
		return PredicateResult{}, failure(resp.Error)
	}
	return resp.result(), nil
}

// refused is the result of a predicate that decoding refused. The error is shared by every call, so its warnings are moved in a copy.
func refused(err *Error) PredicateResult {
	e := *err
	e.Warnings = nil
	return PredicateResult{Error: &e, Warnings: slices.Clone(err.Warnings)}
}

// response is the response to an evaluation or to a batch of them, which has results or an error.
type response struct {
	evalResponse
	Results []evalResponse `json:"results"`
	// View is that of the view call, and TextWarnings what it says of the text of what the view is of.
	View         json.RawMessage `json:"view"`
	TextWarnings []Warning       `json:"text_warnings"`
	// Format is that of the predicate_format call.
	Format string `json:"format"`
}

// evaluate makes a call for one predicate. It asks by id first, and once more with the encoding if the instance has forgotten the predicate or never had it.
func (e *Engine) evaluate(ctx context.Context, op string, c *predicate, members string) (response, error) {
	if !c.tooLong() {
		resp, err := e.evaluateRequest(ctx, op, `{"compiled":`+c.reference()+members+`}`)
		if err != nil || !missed(resp.Error) {
			return resp, err
		}
		members = remember + members
	}
	return e.evaluateRequest(ctx, op, `{"compiled":`+c.encoding+members+`}`)
}

func (e *Engine) evaluateRequest(ctx context.Context, op, request string) (response, error) {
	var resp response
	out, err := e.pool.Call(ctx, caller, "call", op, request)
	if err == nil {
		err = unmarshal(out, &resp)
	}
	return resp, err
}

/*
EvaluateMany evaluates the predicate for each object and returns the results in the same order, as EvaluateDetailed does but in fewer calls of the core. What is wrong with one object is its own Result's Error, and an object that stops the core, such as one that is too large, has ErrInternalError there.

An error means that there are no results: an *Error if the predicate or the variables are wrong, the context's error if it ends midway, or the place of a Go value that can't be encoded.
*/
func (e *Engine) EvaluateMany(ctx context.Context, p *NSPredicate, objects []any, opts EvalOptions) ([]PredicateResult, error) {
	c, err := p.resolve(ctx, e)
	if err != nil {
		return nil, err
	}
	var inputs strings.Builder
	if err := opts.inputs(&inputs); err != nil {
		return nil, err
	}
	results := make([]PredicateResult, len(objects))
	seed := seedFrom(opts.Random)
	b := batch{
		send: func(first int, items string) (response, error) {
			if atomic.LoadUint32(&c.random) == 1 {
				seed.need()
			}
			send := func() (response, error) {
				return e.evaluate(ctx, "evaluate_many", c, `,"objects":[`+items+`]`+inputs.String()+seed.member(first))
			}
			resp, err := send()
			if err == nil && !seed.set && slices.ContainsFunc(resp.Results, func(r evalResponse) bool { return unseeded(r.Error) }) {
				atomic.StoreUint32(&c.random, 1)
				seed.need()
				resp, err = send()
			}
			return resp, err
		},
		item: func(b *strings.Builder, i int) error {
			return within("objects"+atIndex(i), encode(b, objects[i]))
		},
		put: func(i int, r evalResponse) { results[i] = r.result() },
	}
	if err := b.run(len(objects)); err != nil {
		return nil, err
	}
	return results, nil
}

/*
EvaluateAll evaluates each predicate for one object and returns the results in the same order, as EvaluateDetailed does but in fewer calls of the core. What is wrong with one predicate is its own Result's Error, and one that stops the core has ErrInternalError there.

An error means that there are no results: an *Error if the object or the variables are wrong, the context's error if it ends midway, ErrZeroPredicate if one of ps holds no predicate, or the place of a Go value that can't be encoded.
*/
func (e *Engine) EvaluateAll(ctx context.Context, ps []*NSPredicate, object any, opts EvalOptions) ([]PredicateResult, error) {
	results := make([]PredicateResult, len(ps))
	predicates := make([]*predicate, len(ps))
	for i, p := range ps {
		c, err := p.resolve(ctx, e)
		var perr *Error
		switch {
		case err == nil:
			predicates[i] = c
		case errors.As(err, &perr):
			results[i] = refused(perr)
		case itemTooMuch(err):
			results[i] = failedItem(err).result()
		case errors.Is(err, ErrZeroPredicate):
			return nil, fmt.Errorf("%w: predicates%s", err, atIndex(i))
		default:
			return nil, err
		}
	}
	var members strings.Builder
	if err := writeObject(&members, object); err != nil {
		return nil, err
	}
	if err := opts.inputs(&members); err != nil {
		return nil, err
	}
	seed := seedFrom(opts.Random)
	if slices.ContainsFunc(predicates, func(c *predicate) bool { return c != nil && atomic.LoadUint32(&c.random) == 1 }) {
		seed.need()
	}
	// The second round has the encodings of the predicates that the first didn't find by their ids. In both, what has no predicate to send is null, so that each keeps its place, which its random numbers depend on.
	var forgotten []bool
	for _, byID := range []bool{true, false} {
		tail := members.String()
		if !byID {
			tail = remember + tail
		}
		missing := make([]bool, len(ps))
		again := false
		b := batch{
			send: func(first int, items string) (response, error) {
				send := func() (response, error) {
					return e.evaluateRequest(ctx, "evaluate_all", `{"compiled":[`+items+`]`+tail+seed.member(first)+`}`)
				}
				resp, err := send()
				if err != nil || seed.set {
					return resp, err
				}
				asked := false
				for i, r := range resp.Results {
					if unseeded(r.Error) && first+i < len(ps) && predicates[first+i] != nil {
						atomic.StoreUint32(&predicates[first+i].random, 1)
						asked = true
					}
				}
				if asked {
					seed.need()
					return send()
				}
				return resp, err
			},
			item: func(b *strings.Builder, i int) error {
				c := predicates[i]
				switch {
				case c == nil || !byID && !forgotten[i]:
					b.WriteString("null")
				case byID && !c.tooLong():
					b.WriteString(c.reference())
				default:
					b.WriteString(c.encoding)
				}
				return nil
			},
			put: func(i int, r evalResponse) {
				if predicates[i] == nil || !byID && !forgotten[i] {
					return
				}
				if missed(r.Error) {
					missing[i], again = true, true
				}
				results[i] = r.result()
			},
		}
		if err := b.run(len(ps)); err != nil {
			return nil, err
		}
		if !again {
			break
		}
		forgotten = missing
	}
	return results, nil
}

// itemTooMuch is whether a call failed on what it was given, so that in a batch the item to blame can be found.
func itemTooMuch(err error) bool {
	return errors.Is(err, ErrTrapped) || errors.Is(err, ErrRequestTooLarge)
}

// failedItem is the result of a batch's item that stopped the core or is too large for it.
func failedItem(err error) evalResponse {
	message := "evaluating this item stopped the core, which ran out of memory or has a bug"
	if errors.Is(err, ErrRequestTooLarge) {
		message = "this item is too large for the core"
	}
	return evalResponse{Error: &Error{Code: CodeInternalError, Message: message, Phase: "internal"}}
}

// batch sends items in chunks.
type batch struct {
	// send makes one call with items, joined by commas, of which the first is item first.
	send func(first int, items string) (response, error)
	// item writes the encoding of item i.
	item func(b *strings.Builder, i int) error
	// put takes the result of item i. The results come in order.
	put func(i int, r evalResponse)

	// probed is set once a call without items has shown that it isn't what the items share that is too much for the core.
	probed bool
}

// run sends n items. If there are none it still makes a call, which reads what the items would share and finds an engine that is closed.
func (b *batch) run(n int) error {
	if n == 0 {
		return b.probe()
	}
	var text strings.Builder
	// ends[i] is where item first+i ends in text, with its comma.
	var ends []int
	first := 0
	for i := range n {
		start := text.Len()
		if err := b.item(&text, i); err != nil {
			return err
		}
		text.WriteByte(',')
		if len(ends) == chunkItems || len(ends) > 0 && text.Len()-1 > chunkBytes {
			// this item is the first of the next chunk
			items := text.String()
			if err := b.chunk(first, items[:start], ends); err != nil {
				return err
			}
			text.Reset()
			text.WriteString(items[start:])
			first, ends = i, nil
		}
		ends = append(ends, text.Len())
	}
	return b.chunk(first, text.String(), ends)
}

// probe makes the call without items, which fails if what they share is wrong or too much for the core.
func (b *batch) probe() error {
	resp, err := b.send(0, "")
	if err == nil && resp.Error != nil {
		err = failure(resp.Error)
	}
	return err
}

// chunk makes the call for the items that end at ends, of which first is the first. If they stop the core, or are too large for it, it finds the one to blame by halves.
func (b *batch) chunk(first int, items string, ends []int) error {
	resp, err := b.send(first, items[:len(items)-1])
	if itemTooMuch(err) {
		if !b.probed {
			if err := b.probe(); err != nil {
				return err
			}
			b.probed = true
		}
		if len(ends) == 1 {
			b.put(first, failedItem(err))
			return nil
		}
		half := len(ends) / 2
		cut := ends[half-1]
		if err := b.chunk(first, items[:cut], ends[:half]); err != nil {
			return err
		}
		rest := make([]int, 0, len(ends)-half)
		for _, end := range ends[half:] {
			rest = append(rest, end-cut)
		}
		return b.chunk(first+half, items[cut:], rest)
	}
	if err != nil {
		return err
	}
	if resp.Error != nil {
		return failure(resp.Error)
	}
	if len(resp.Results) != len(ends) {
		return fmt.Errorf("foundation: unreadable response: %d results for %d items", len(resp.Results), len(ends))
	}
	for i, r := range resp.Results {
		b.put(first+i, r)
	}
	return nil
}

// WithRelease returns the predicate as another macOS release reads it, by name, build or version. Empty means the default, the latest stable release. The error is an *Error if the release doesn't parse it.
func (p *NSPredicate) WithRelease(name string) (*NSPredicate, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.WithRelease(context.Background(), p, name)
}

// PredicateWithSubstitutionVariables is predicateWithSubstitutionVariables:, the predicate with the values in the places of their $variables. The variables without one stay. The error is an *Error if a value can't take the place of its variable.
func (p *NSPredicate) PredicateWithSubstitutionVariables(substitutionVariables map[string]any) (*NSPredicate, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.PredicateWithSubstitutionVariables(context.Background(), p, substitutionVariables)
}

// WithRelease is NSPredicate.WithRelease with a context.
func (e *Engine) WithRelease(ctx context.Context, p *NSPredicate, name string) (*NSPredicate, error) {
	return p.derive(ctx, e, "with_release", func(b *strings.Builder) error { return writeRelease(b, name) })
}

// PredicateWithSubstitutionVariables is NSPredicate.PredicateWithSubstitutionVariables with a context.
func (e *Engine) PredicateWithSubstitutionVariables(ctx context.Context, p *NSPredicate, vars map[string]any) (*NSPredicate, error) {
	return p.derive(ctx, e, "with_substitution_variables", func(b *strings.Builder) error { return writeVariables(b, vars) })
}

func (p *NSPredicate) derive(ctx context.Context, e *Engine, op string, members func(*strings.Builder) error) (*NSPredicate, error) {
	c, err := p.resolve(ctx, e)
	if err != nil {
		return nil, err
	}
	var b strings.Builder
	b.WriteString(`{"compiled":`)
	b.WriteString(c.encoding)
	if err := members(&b); err != nil {
		return nil, err
	}
	b.WriteByte('}')
	made, err := e.compiled(ctx, op, b.String())
	if err != nil {
		return nil, err
	}
	// nothing else has it yet, so its state can still be added to
	if s := made.load(); s != nil && !p.fromFormat() {
		s.differs, err = p.differences(ctx, e)
		// A part whose text the library refuses has no warnings to give. Any other failure would lose them without a word.
		var refused *Error
		if err != nil && !errors.As(err, &refused) {
			return nil, err
		}
	}
	return made, nil
}

// fromFormat is whether the predicate has a format, or claims to have one, which is what the library needs to say everything about its text.
func (p *NSPredicate) fromFormat() bool {
	s := p.load()
	return s != nil && s.encoding != "" && !s.built
}

/*
differences are the text-differs of the parts of a predicate that wasn't compiled from a format. A view doesn't show what differs, so the library can't say it of the whole.

Each node keeps what was said of what it was read from, and a predicate from a format is asked for what is said of it. The error is that of the first one that couldn't be asked, and the warnings are then those of the others.
*/
func (p *NSPredicate) differences(ctx context.Context, e *Engine) ([]Warning, error) {
	return differencesOf(ctx, e, p)
}

// differencesOf is differences for a predicate or an expression.
func differencesOf(ctx context.Context, e *Engine, root any) ([]Warning, error) {
	var found []Warning
	var failed error
	add := func(warnings []Warning) {
		for _, w := range warnings {
			if w.Code == CodeTextDiffers && !slices.Contains(found, w) {
				found = append(found, w)
			}
		}
	}
	seen := map[any]bool{}
	left := []any{root}
	for len(left) > 0 {
		part := left[len(left)-1]
		left = left[:len(left)-1]
		if seen[part] {
			continue
		}
		seen[part] = true
		var n *node
		switch x := part.(type) {
		case *NSExpression:
			if x != nil {
				n = &x.node
			}
		case Predicate:
			base := baseOf(x)
			if base == nil {
				continue
			}
			if s := base.load(); s != nil {
				add(s.differs)
			}
			if Predicate(base) != root && base.fromFormat() {
				resp, err := base.appleText(ctx, e)
				if err == nil {
					add(resp.Warnings)
				} else if failed == nil {
					failed = err
				}
				continue
			}
			// one from a format is read only where it has been taken apart already
			n = base.parts.Load()
		}
		if n == nil {
			continue
		}
		add(n.textWarnings)
		for _, f := range n.fields {
			left = append(left, f.parts...)
		}
	}
	return found, failed
}

// Release is the full name of the macOS release the predicate behaves as, such as 27.2.1-26B131. Where another was asked for, Warnings says so.
func (p *NSPredicate) Release() string {
	if c, err := p.encoded(); err == nil {
		return c.release
	}
	return ""
}

// Warnings are the notes about how the predicate was made. Each evaluation reports them too.
func (p *NSPredicate) Warnings() []Warning {
	if c, err := p.encoded(); err == nil && len(c.warnings) > 0 {
		return slices.Clone(c.warnings)
	}
	return nil
}

/*
CanonicalFormat returns a format and its arguments that Engine.PredicateFromCanonical makes the same tree of, for the same release. The same tree always has the same canonical format.

The arguments are KeyPath for %K, and nil, bool, int64, float64, string, time.Time, []byte, []any and map[string]any. The caller may change them.

A predicate made from parts can have what no format has, and then CanonicalWarnings says so.
*/
func (p *NSPredicate) CanonicalFormat() (string, []any) {
	c, err := p.encoded()
	if err != nil {
		return "", nil
	}
	// newPredicate has read them once, so there is no error here.
	args, _ := decodeArguments(c.derived.Canonical.Arguments)
	return c.derived.Canonical.Format, args
}

// CanonicalWarnings are the notes about the canonical format, such as that it is only the closest one there is.
func (p *NSPredicate) CanonicalWarnings() []Warning {
	if c, err := p.encoded(); err == nil && len(c.derived.Canonical.Warnings) > 0 {
		return slices.Clone(c.derived.Canonical.Warnings)
	}
	return nil
}

// appleText is the response of predicate_format: for the compiled predicate, or for the view of one made from parts that can't be compiled.
func (p *NSPredicate) appleText(ctx context.Context, e *Engine) (response, error) {
	var resp response
	c, err := p.resolve(ctx, e)
	var refused *Error
	switch {
	case err == nil:
		resp, err = e.evaluate(ctx, "predicate_format", c, "")
	case errors.As(err, &refused) && p.load() != nil && p.load().encoding == "":
		var view string
		if view, err = viewText(ctx, e, p); err != nil {
			break
		}
		var b strings.Builder
		b.WriteString(`{"view":` + view)
		if err = writeRelease(&b, p.parts.Load().release); err != nil {
			break
		}
		b.WriteByte('}')
		resp, err = e.evaluateRequest(ctx, "predicate_format", b.String())
	}
	if err == nil && resp.Error != nil {
		resp.Error.Warnings = resp.Warnings
		err = failure(resp.Error)
	}
	return resp, err
}

/*
PredicateFormat is predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed back, which CanonicalFormat can.

It is empty where there is no text: for a predicate that was never made, or whose encoding or parts the library refuses, one whose text is too long, and also where the shared engine fails. Engine.PredicateFormat says which.
*/
func (p *NSPredicate) PredicateFormat() string {
	e, err := SharedEngine()
	if err != nil {
		return ""
	}
	resp, err := p.appleText(context.Background(), e)
	if err != nil {
		return ""
	}
	return resp.Format
}

/*
PredicateFormatWarnings are the notes about PredicateFormat: text-unconfirmed where no recording shows that NSPredicate has that text, and text-differs where it is known to have another one.

A part of a predicate has the text-differs of the whole one too, and one made from others has theirs. Where PredicateFormat is empty they are nil, which then says nothing about the text.
*/
func (p *NSPredicate) PredicateFormatWarnings() []Warning {
	e, err := SharedEngine()
	if err != nil {
		return nil
	}
	_, warnings, err := e.PredicateFormat(context.Background(), p)
	if err != nil {
		return nil
	}
	return warnings
}

/*
PredicateFormat is NSPredicate's PredicateFormat and PredicateFormatWarnings with a context, on this engine, and with an error where there is no text.

The error is an *Error where the library refuses the predicate, such as one with an operator number that isn't Apple's, or its text, which can be too long. It is ErrZeroPredicate for a predicate that was never made, and otherwise that of the engine or the context.
*/
func (e *Engine) PredicateFormat(ctx context.Context, p *NSPredicate) (string, []Warning, error) {
	resp, err := p.appleText(ctx, e)
	if err != nil {
		return "", nil, err
	}
	warnings := resp.Warnings
	if !p.fromFormat() {
		found, err := p.differences(ctx, e)
		if err != nil {
			return "", nil, err
		}
		for _, w := range found {
			if !slices.Contains(warnings, w) {
				warnings = append(warnings, w)
			}
		}
	}
	if len(warnings) == 0 {
		warnings = nil
	}
	return resp.Format, warnings, nil
}

/*
String is description, which is PredicateFormat. CanonicalFormat is the text that can always be parsed back.

One that has no text says why, as <no predicate: ...>.
*/
func (p *NSPredicate) String() string {
	if p == nil || p.load() == nil {
		return "<no predicate>"
	}
	e, err := SharedEngine()
	if err == nil {
		var resp response
		if resp, err = p.appleText(context.Background(), e); err == nil {
			return resp.Format
		}
	}
	return "<no predicate: " + cut(err.Error()) + ">"
}

// releaseKey is whether the predicate has no format, and then the release it was asked for.
func (p *NSPredicate) releaseKey(c *predicate) (built bool, asked string) {
	if c.encoding == "" {
		return true, p.parts.Load().release
	}
	return c.built, c.asked
}

/*
Hash is a hash that is the same for predicates that are Equal, and is the same in every process and binding. It compiles nothing.

For a predicate without a format it is the hash of its parts, which are read from the core if it was loaded from an encoding.
*/
func (p *NSPredicate) Hash() uint64 {
	c := p.load()
	if c == nil {
		return 0
	}
	if built, _ := p.releaseKey(c); built {
		if _, err := p.node(context.Background(), nil); err == nil {
			return hashOf(p)
		}
	}
	return c.hash
}

/*
Equal is strict equality, and compiles nothing. Two predicates from formats are equal if the release, the format and arguments, and the type of each constant are the same. Two without a format, which were made from parts, are equal if their parts are, and they were asked for the same release. One of each is never equal.

SameTree and IsEqual are looser.
*/
func (p *NSPredicate) Equal(other Predicate) bool {
	q := baseOf(other)
	a, b := p.load(), q.load()
	if a == nil || b == nil {
		return a == b
	}
	builtA, askedA := p.releaseKey(a)
	builtB, askedB := q.releaseKey(b)
	switch {
	case p == q:
		return true
	case builtA != builtB || askedA != askedB:
		return false
	case !builtA:
		return a.derived.Key == b.derived.Key
	}
	_, errA := p.node(context.Background(), nil)
	_, errB := q.node(context.Background(), nil)
	if errA != nil || errB != nil {
		// a loaded one that the core can't read
		return errA != nil && errB != nil && a.encoding != "" && a.derived.Key == b.derived.Key
	}
	return equalParts(p, q)
}

// SameTree is whether the two have the same tree, whatever their releases and the formats they were compiled from. It is false if either can't be compiled.
func (p *NSPredicate) SameTree(other Predicate) bool {
	q := baseOf(other)
	a, errA := p.encoded()
	b, errB := q.encoded()
	if errA != nil || errB != nil {
		return p.load() == nil && q.load() == nil
	}
	return a.derived.TreeKey == b.derived.TreeKey
}

// IsEqual is NSPredicate's isEqual:, which compares the trees and takes 1, 1.0 and true for the same.
func (p *NSPredicate) IsEqual(other Predicate) (bool, error) {
	a, err := p.encoded()
	if err != nil {
		return false, err
	}
	b, err := baseOf(other).encoded()
	if err != nil {
		return false, err
	}
	if a.derived.AppleKey != b.derived.AppleKey {
		return false, nil
	}
	// a real past 2^53 is equal to several integers that aren't equal to each other
	numbers, others := a.derived.AppleNumbers, b.derived.AppleNumbers
	for i := range min(len(numbers), len(others)) {
		if numbers[i] != nil && others[i] != nil && *numbers[i] != *others[i] {
			return false, nil
		}
	}
	return true, nil
}

// MarshalJSON returns the encoding, which is a JSON object. Its receiver is a pointer, so encoding/json writes an NSPredicate held by value as {}.
func (p *NSPredicate) MarshalJSON() ([]byte, error) {
	c, err := p.encoded()
	if err != nil {
		return nil, err
	}
	return []byte(c.encoding), nil
}

// UnmarshalJSON reads an encoding. It only checks that it isn't of a later version, for which the error is an *Error, and that it is JSON with the fields that the methods need. The first call that evaluates the predicate or makes another of it checks the rest. By convention null changes nothing.
func (p *NSPredicate) UnmarshalJSON(data []byte) error {
	if string(data) == "null" {
		return nil
	}
	return p.UnmarshalBinary(data)
}

// MarshalBinary returns the encoding, the same as MarshalJSON.
func (p *NSPredicate) MarshalBinary() ([]byte, error) {
	return p.MarshalJSON()
}

var errHasParts = errors.New("foundation: can't unmarshal into a predicate that was made from parts or has been taken apart")

// UnmarshalBinary reads an encoding as UnmarshalJSON does.
func (p *NSPredicate) UnmarshalBinary(data []byte) error {
	if p == nil {
		return ErrZeroPredicate
	}
	if p.parts.Load() != nil {
		return errHasParts
	}
	// The version is read alone first, since a later one can have other members.
	var layout struct {
		Version uint64 `json:"version"`
	}
	var encoding struct {
		Release   string          `json:"release"`
		Requested string          `json:"requested"`
		Source    json.RawMessage `json:"source"`
		Derived   derived         `json:"derived"`
	}
	if !utf8.Valid(data) {
		return errors.New("foundation: not an encoded predicate: it is not valid UTF-8")
	}
	if err := json.Unmarshal(data, &layout); err != nil {
		return fmt.Errorf("foundation: not an encoded predicate: %w", cutError{err})
	}
	if layout.Version < 1 {
		return errors.New("foundation: not an encoded predicate: it has no version")
	}
	if layout.Version > encodingVersion {
		message := fmt.Sprintf("this compiled predicate was made by a newer version of this library: its encoding version is %d, and this library reads up to %d", layout.Version, encodingVersion)
		return &Error{Code: CodeCompiledTooNew, Message: message, Phase: "request"}
	}
	if err := json.Unmarshal(data, &encoding); err != nil {
		return fmt.Errorf("foundation: not an encoded predicate: %w", cutError{err})
	}
	c, err := newPredicate(string(data), encoding.Release, nil, encoding.Derived)
	if err != nil {
		return fmt.Errorf("foundation: not an encoded predicate: %w", cutError{err})
	}
	if string(encoding.Source) == "null" {
		c.built, c.asked = true, encoding.Requested
	}
	c.decoding = make(chan struct{}, 1)
	p.state.Store(c)
	return nil
}
