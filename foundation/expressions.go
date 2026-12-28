// Expressions on their own, over the calls of spec/foundation/wire.md, "Expressions".

package foundation

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"sync/atomic"
)

/*
ExpressionWithFormat is expressionWithFormat:argumentArray:, with args as PredicateWithFormat takes them.

A format that is wrong is an *Error. Engine.ExpressionWithFormat takes a release.
*/
func ExpressionWithFormat(format string, args ...any) (*NSExpression, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.ExpressionWithFormat(context.Background(), format, args)
}

// ExpressionWithFormat is the function of that name with a context, and with the release of ForRelease.
func (e *Engine) ExpressionWithFormat(ctx context.Context, format string, args []any, opts ...CompileOption) (*NSExpression, error) {
	var b strings.Builder
	if err := writeFormat(&b, format, args); err != nil {
		return nil, err
	}
	if err := writeRelease(&b, releaseOf(opts)); err != nil {
		return nil, err
	}
	b.WriteByte('}')
	var resp struct {
		View     json.RawMessage `json:"view"`
		Release  string          `json:"release"`
		Warnings []Warning       `json:"warnings"`
		Error    *Error          `json:"error"`
		// TextWarnings are about the text of the expression, which a predicate that is made with it keeps.
		TextWarnings []Warning `json:"text_warnings"`
	}
	if err := e.expressionCall(ctx, "expression", b.String(), &resp); err != nil {
		return nil, err
	}
	if resp.Error != nil {
		if len(resp.Warnings) > 0 {
			resp.Error.Warnings = resp.Warnings
		}
		return nil, failure(resp.Error)
	}
	root, err := readView(resp.View, resp.Release, resp.TextWarnings...)
	if err != nil {
		return nil, fmt.Errorf("foundation: unreadable response: %w", err)
	}
	expression, ok := root.(*NSExpression)
	if !ok {
		return nil, errors.New("foundation: unreadable response: the view isn't of an expression")
	}
	return expression, nil
}

func (e *Engine) expressionCall(ctx context.Context, op, request string, resp any) error {
	out, err := e.pool.Call(ctx, caller, "call", op, request)
	if err != nil {
		return err
	}
	return unmarshal(out, resp)
}

/*
ExpressionValueWithObject is expressionValueWithObject:context:, with the variables as the context, which can be nil. The value is one of the Go types that NSExpression.ConstantValue returns.

Where NSExpression raises an exception, the error is an *Error.
*/
func (x *NSExpression) ExpressionValueWithObject(object any, variables map[string]any) (any, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.ExpressionValueWithObject(context.Background(), x, object, EvalOptions{Variables: variables})
}

// ExpressionValueWithObject is NSExpression.ExpressionValueWithObject with a context and options, and with the release of ForRelease.
func (e *Engine) ExpressionValueWithObject(ctx context.Context, expression *NSExpression, object any, opts EvalOptions, more ...CompileOption) (any, error) {
	view, err := viewText(ctx, e, expression)
	if err != nil {
		return nil, err
	}
	var b strings.Builder
	b.WriteString(`{"view":` + view)
	if err := writeObject(&b, object); err != nil {
		return nil, err
	}
	if err := opts.inputs(&b); err != nil {
		return nil, err
	}
	if err := writeRelease(&b, releaseOf(more)); err != nil {
		return nil, err
	}
	var resp struct {
		Value    json.RawMessage `json:"value"`
		Warnings []Warning       `json:"warnings"`
		Error    *Error          `json:"error"`
	}
	seed := seedFrom(opts.Random)
	if atomic.LoadUint32(&expression.asksSeed) == 1 {
		seed.need()
	}
	send := func() error {
		return e.expressionCall(ctx, "expression_value", b.String()+seed.member(0)+"}", &resp)
	}
	err = send()
	if err == nil && !seed.set && unseeded(resp.Error) {
		atomic.StoreUint32(&expression.asksSeed, 1)
		seed.need()
		resp.Error, resp.Warnings = nil, nil
		err = send()
	}
	if err != nil {
		return nil, err
	}
	if resp.Error != nil {
		if len(resp.Warnings) > 0 {
			resp.Error.Warnings = resp.Warnings
		}
		return nil, failure(resp.Error)
	}
	return readValue(resp.Value)
}

// readValue is the value of an expression. A date that can't be read is what is wrong with the evaluation, and anything else is a response that the core can't have written.
func readValue(value json.RawMessage) (any, error) {
	decoded, err := decodeJSON(value)
	if err == nil {
		decoded, err = decodeValue(decoded)
	}
	var perr *Error
	switch {
	case errors.As(err, &perr):
		perr.Phase = "evaluate"
		return nil, perr
	case err != nil:
		return nil, fmt.Errorf("foundation: unreadable response: %w", err)
	}
	return decoded, nil
}
