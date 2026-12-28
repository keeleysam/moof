package foundation

import (
	"errors"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf8"
)

/*
The errors that aren't about a predicate, for errors.Is. What is returned wraps them with the details.

An error about a predicate is an *Error instead: errors.As gives its code, phase and position, and errors.Is compares its code with a sentinel such as ErrReleaseDoesntParse. A Go value that can't be encoded is neither, and its message says where the value is.
*/
var (
	// ErrEngineClosed is the error of a call on an Engine after Close.
	ErrEngineClosed = errors.New("foundation: engine is closed")

	// ErrTrapped is the error of a call that stopped the WebAssembly core: it ran out of memory, or has a bug. Other calls aren't affected, and the Engine can go on being used.
	ErrTrapped = errors.New("foundation: the call stopped the core, which ran out of memory or has a bug")

	// ErrRequestTooLarge is the error of a call whose request is at least as large as all the memory an instance may have, so that no instance is asked. In a batch it is the item that is too large that has ErrInternalError, unless it is what the items share.
	ErrRequestTooLarge = errors.New("foundation: the request is too large for the module")

	// ErrZeroPredicate is the error of using a nil *NSPredicate or the zero value, which holds no predicate.
	ErrZeroPredicate = errors.New("foundation: the predicate is nil or was never made")
)

// Error is an error reported by the library for a predicate, a regular expression or a comparison of strings, as opposed to a failure of the engine itself.
type Error struct {
	Code     string `json:"code"`
	Message  string `json:"message"`
	Phase    string `json:"phase,omitempty"`
	Position *int   `json:"position,omitempty"`
	// Values are the parts of the message by name, such as ICU's name for what is wrong with a regular expression.
	Values map[string]any `json:"values,omitempty"`

	// Warnings are the notes about the release that was asked for and how it reads the predicate, when making or evaluating a predicate failed: the functions and methods that make a predicate set it, and so do the check of an unmarshalled predicate and EvaluateWithObject. It is nil if there are none, and in a PredicateResult, which has Warnings of its own. It isn't part of the JSON.
	Warnings []Warning `json:"-"`
}

// Error is safe on a nil *Error, such as a successful PredicateResult's, which is not nil once it is stored in an error.
func (e *Error) Error() string {
	if e == nil {
		return "<nil>"
	}
	return e.Code + ": " + e.Message
}

// Is reports whether target is the sentinel of this error's code, such as ErrReleaseDoesntParse, for errors.Is.
func (e *Error) Is(target error) bool {
	code, ok := target.(codeError)
	return ok && e != nil && e.Code == string(code)
}

// codeError is the type of the Err sentinels in codes.go.
type codeError Code

func (c codeError) Error() string { return string(c) }

// valueError is a value of the caller's that can't be encoded. The steps lead to it, the innermost first, such as ["k"], [2] and object.
type valueError struct {
	steps   []string
	message string
}

func valueErrorf(format string, args ...any) error {
	return &valueError{message: fmt.Sprintf(format, args...)}
}

// maxText is how much of a text that can be of any length, such as a key or one made of untrusted bytes, an error message keeps.
const maxText = 200

// cut is s, or its beginning if it is longer than maxText.
func cut(s string) string {
	if len(s) <= maxText {
		return s
	}
	end := maxText
	for end > 0 && !utf8.RuneStart(s[end]) {
		end--
	}
	return s[:end] + "..."
}

// cutError is an error whose message is cut, for one that can quote untrusted bytes at any length.
type cutError struct{ err error }

func (e cutError) Error() string { return cut(e.err.Error()) }

func (e cutError) Unwrap() error { return e.err }

// maxSteps is how many steps an error shows, since a cyclic value has a thousand.
const maxSteps = 8

func (e *valueError) Error() string {
	var b strings.Builder
	b.WriteString("foundation: ")
	for i := len(e.steps) - 1; i >= 0; i-- {
		if len(e.steps)-i > maxSteps {
			b.WriteString("...")
			break
		}
		b.WriteString(e.steps[i])
	}
	if len(e.steps) > 0 {
		b.WriteString(": ")
	}
	b.WriteString(cut(e.message))
	return b.String()
}

// within adds a step to the way to a value that can't be encoded.
func within(step string, err error) error {
	var v *valueError
	if errors.As(err, &v) {
		v.steps = append(v.steps, step)
	}
	return err
}

// atSet ends the way to a value at a set that it is in, as a set has no indexes to go on with.
func atSet(err error) error {
	var v *valueError
	if errors.As(err, &v) {
		v.steps = nil
	}
	return err
}

func atIndex(i int) string { return "[" + strconv.Itoa(i) + "]" }

func atKey(k string) string { return "[" + strconv.Quote(cut(k)) + "]" }
