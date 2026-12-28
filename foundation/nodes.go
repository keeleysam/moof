// What a predicate is made of, as Apple's classes show it: NSComparisonPredicate, NSCompoundPredicate and NSExpression, and how a view of them is read and written (spec/foundation/wire.md, "Views").

package foundation

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"hash"
	"hash/fnv"
	"maps"
	"math"
	"slices"
	"strconv"
	"strings"
	"sync/atomic"
)

// The core reads no longer a view. A node that is used in many places is written in each, so one can be far longer than what it is made of.
const maxViewBytes = 16 << 20

type nodeKind uint8

// fieldType is what a field of a node holds.
type fieldType uint8

const (
	fieldExpression fieldType = iota
	fieldOptionalExpression
	fieldExpressions
	fieldPredicate
	fieldPredicates
	fieldValue
	fieldText
	// fieldOptionalText is left out of a view where there is none, and isn't compared.
	fieldOptionalText
	fieldBool
	fieldNumber
)

// isNodes is whether the field holds other nodes.
func (t fieldType) isNodes() bool { return t <= fieldPredicates }

func (t fieldType) isList() bool { return t == fieldExpressions || t == fieldPredicates }

type kindInfo struct {
	name       string
	number     uint8
	expression bool
	// expressionType is that of a kind of expression which has one of Apple's.
	expressionType NSExpressionType
	fields         []fieldInfo
}

type fieldInfo struct {
	name string
	typ  fieldType
}

var kindsByName = func() map[string]nodeKind {
	all := map[string]nodeKind{}
	for i := 1; i < len(nodeKinds); i++ {
		all[nodeKinds[i].name] = nodeKind(i)
	}
	return all
}()

// node is what a predicate or an expression is made of. Nothing in it changes once it can be seen, apart from the hash, which is kept when it has been worked out.
type node struct {
	kind nodeKind
	// fields are in the order of the kind's.
	fields []field
	// release is the one that a predicate made from parts was asked for, or empty for none. That of an expression is the one that it was read for.
	release string
	// releaseSet says that release is one that the expression was read or handed out for, so that what it is made of is handed out for it too.
	releaseSet bool
	// textWarnings are what the library said of the text of the predicate that the node was read from.
	textWarnings []Warning
	// self is the predicate whose node this is, as its class.
	self Predicate
	hash atomic.Pointer[uint64]
}

type field struct {
	// number is a number of an enum's, or 1 for true.
	number uint64
	// text is a text, or a constant's value as a view writes it.
	text string
	// parts are the nodes, each a *NSExpression, a Predicate or nil. An expression that there needn't be is absent.
	parts []any
}

var errNilNode = fmt.Errorf("foundation: a node is nil or was never made: %w", ErrZeroPredicate)

/*
Predicate is an *NSPredicate, an *NSComparisonPredicate or an *NSCompoundPredicate. Apple's last two are subclasses of the first, which Go doesn't have, so this is an extra for what can be any of them, such as a list of subpredicates. A type switch on it tells them apart.

A plain *NSPredicate that PredicateWithFormat returned can be of any kind. NSPredicate.Subclass gives it as its class.
*/
type Predicate interface {
	// Base is the predicate as an *NSPredicate, which the methods of Engine take.
	Base() *NSPredicate
	EvaluateWithObject(object any, substitutionVariables ...map[string]any) (bool, error)
	Equal(other Predicate) bool
	Hash() uint64
	String() string
	// PredicateFormat is predicateFormat, and PredicateFormatWarnings are the notes about it.
	PredicateFormat() string
	PredicateFormatWarnings() []Warning
	sealed()
}

/*
NSComparisonPredicate is a comparison of two expressions. It is an NSPredicate, and has its methods.

One that is made from parts is compiled when that is first needed, which is also when an error in it is found, such as a part that is nil. It behaves as the release of ForRelease, or else the default.

Use it as a pointer. encoding/json writes one that is held by value as {}, as it does an NSPredicate, and it unmarshals into a nil pointer of this type, such as a field of a struct.
*/
type NSComparisonPredicate struct{ *NSPredicate }

// NSCompoundPredicate is NOT, AND or OR of predicates. As NSComparisonPredicate, it is an NSPredicate, and one that is made from parts is compiled when that is first needed.
type NSCompoundPredicate struct{ *NSPredicate }

/*
NSExpression is one side of a comparison, or a part of one. ExpressionType says which of the accessors it has. The others return a zero value, where Apple's raise.

It never changes and is safe for concurrent use. Use it as a *NSExpression and don't copy the value.
*/
type NSExpression struct {
	node node
	// asksSeed is 1 once an evaluation has asked for a seed, so that the next ones are sent one at once. It is read and written atomically.
	asksSeed uint32
}

// Base returns the predicate itself.
func (p *NSPredicate) Base() *NSPredicate { return p }

func (p *NSPredicate) sealed() {}

// baseOf is the *NSPredicate of p, which is nil for a nil of any of the three types.
func baseOf(p Predicate) *NSPredicate {
	if p == nil {
		return nil
	}
	return p.Base()
}

/*
The methods of NSPredicate on its two classes. Go would promote them through the embedded pointer, which panics where the class itself is a nil pointer, so each class has its own that goes through Base.
*/

// Base returns the predicate as an *NSPredicate, which is nil for a nil pointer.
func (c *NSComparisonPredicate) Base() *NSPredicate {
	if c == nil {
		return nil
	}
	return c.NSPredicate
}

// EvaluateWithObject is NSPredicate.EvaluateWithObject.
func (c *NSComparisonPredicate) EvaluateWithObject(object any, substitutionVariables ...map[string]any) (bool, error) {
	return c.Base().EvaluateWithObject(object, substitutionVariables...)
}

// EvaluateDetailed is NSPredicate.EvaluateDetailed.
func (c *NSComparisonPredicate) EvaluateDetailed(object any, opts EvalOptions) (PredicateResult, error) {
	return c.Base().EvaluateDetailed(object, opts)
}

// EvaluateMany is NSPredicate.EvaluateMany.
func (c *NSComparisonPredicate) EvaluateMany(objects []any, opts EvalOptions) ([]PredicateResult, error) {
	return c.Base().EvaluateMany(objects, opts)
}

// WithRelease is NSPredicate.WithRelease.
func (c *NSComparisonPredicate) WithRelease(name string) (*NSPredicate, error) {
	return c.Base().WithRelease(name)
}

// PredicateWithSubstitutionVariables is NSPredicate.PredicateWithSubstitutionVariables.
func (c *NSComparisonPredicate) PredicateWithSubstitutionVariables(substitutionVariables map[string]any) (*NSPredicate, error) {
	return c.Base().PredicateWithSubstitutionVariables(substitutionVariables)
}

// Release is NSPredicate.Release.
func (c *NSComparisonPredicate) Release() string { return c.Base().Release() }

// Warnings is NSPredicate.Warnings.
func (c *NSComparisonPredicate) Warnings() []Warning { return c.Base().Warnings() }

// PredicateFormat is NSPredicate.PredicateFormat.
func (c *NSComparisonPredicate) PredicateFormat() string { return c.Base().PredicateFormat() }

// PredicateFormatWarnings is NSPredicate.PredicateFormatWarnings.
func (c *NSComparisonPredicate) PredicateFormatWarnings() []Warning {
	return c.Base().PredicateFormatWarnings()
}

// CanonicalFormat is NSPredicate.CanonicalFormat.
func (c *NSComparisonPredicate) CanonicalFormat() (string, []any) { return c.Base().CanonicalFormat() }

// CanonicalWarnings is NSPredicate.CanonicalWarnings.
func (c *NSComparisonPredicate) CanonicalWarnings() []Warning { return c.Base().CanonicalWarnings() }

// String is NSPredicate.String.
func (c *NSComparisonPredicate) String() string { return c.Base().String() }

// Hash is NSPredicate.Hash.
func (c *NSComparisonPredicate) Hash() uint64 { return c.Base().Hash() }

// Equal is NSPredicate.Equal.
func (c *NSComparisonPredicate) Equal(other Predicate) bool { return c.Base().Equal(other) }

// SameTree is NSPredicate.SameTree.
func (c *NSComparisonPredicate) SameTree(other Predicate) bool { return c.Base().SameTree(other) }

// IsEqual is NSPredicate.IsEqual.
func (c *NSComparisonPredicate) IsEqual(other Predicate) (bool, error) {
	return c.Base().IsEqual(other)
}

// Subclass is NSPredicate.Subclass.
func (c *NSComparisonPredicate) Subclass() (Predicate, error) { return c.Base().Subclass() }

// MarshalJSON is NSPredicate.MarshalJSON.
func (c *NSComparisonPredicate) MarshalJSON() ([]byte, error) { return c.Base().MarshalJSON() }

// MarshalBinary is NSPredicate.MarshalBinary.
func (c *NSComparisonPredicate) MarshalBinary() ([]byte, error) { return c.Base().MarshalBinary() }

// UnmarshalJSON is NSPredicate.UnmarshalJSON for the encoding of a comparison predicate, and an error for that of another kind. By convention null changes nothing.
func (c *NSComparisonPredicate) UnmarshalJSON(data []byte) error {
	if string(data) == "null" {
		return nil
	}
	return c.UnmarshalBinary(data)
}

// UnmarshalBinary reads an encoding as UnmarshalJSON does.
func (c *NSComparisonPredicate) UnmarshalBinary(data []byte) error {
	if c == nil {
		return ErrZeroPredicate
	}
	p, err := unmarshalKind(c.NSPredicate, data, "comparison")
	if err == nil {
		c.NSPredicate = p
	}
	return err
}

// Base returns the predicate as an *NSPredicate, which is nil for a nil pointer.
func (c *NSCompoundPredicate) Base() *NSPredicate {
	if c == nil {
		return nil
	}
	return c.NSPredicate
}

// EvaluateWithObject is NSPredicate.EvaluateWithObject.
func (c *NSCompoundPredicate) EvaluateWithObject(object any, substitutionVariables ...map[string]any) (bool, error) {
	return c.Base().EvaluateWithObject(object, substitutionVariables...)
}

// EvaluateDetailed is NSPredicate.EvaluateDetailed.
func (c *NSCompoundPredicate) EvaluateDetailed(object any, opts EvalOptions) (PredicateResult, error) {
	return c.Base().EvaluateDetailed(object, opts)
}

// EvaluateMany is NSPredicate.EvaluateMany.
func (c *NSCompoundPredicate) EvaluateMany(objects []any, opts EvalOptions) ([]PredicateResult, error) {
	return c.Base().EvaluateMany(objects, opts)
}

// WithRelease is NSPredicate.WithRelease.
func (c *NSCompoundPredicate) WithRelease(name string) (*NSPredicate, error) {
	return c.Base().WithRelease(name)
}

// PredicateWithSubstitutionVariables is NSPredicate.PredicateWithSubstitutionVariables.
func (c *NSCompoundPredicate) PredicateWithSubstitutionVariables(substitutionVariables map[string]any) (*NSPredicate, error) {
	return c.Base().PredicateWithSubstitutionVariables(substitutionVariables)
}

// Release is NSPredicate.Release.
func (c *NSCompoundPredicate) Release() string { return c.Base().Release() }

// Warnings is NSPredicate.Warnings.
func (c *NSCompoundPredicate) Warnings() []Warning { return c.Base().Warnings() }

// PredicateFormat is NSPredicate.PredicateFormat.
func (c *NSCompoundPredicate) PredicateFormat() string { return c.Base().PredicateFormat() }

// PredicateFormatWarnings is NSPredicate.PredicateFormatWarnings.
func (c *NSCompoundPredicate) PredicateFormatWarnings() []Warning {
	return c.Base().PredicateFormatWarnings()
}

// CanonicalFormat is NSPredicate.CanonicalFormat.
func (c *NSCompoundPredicate) CanonicalFormat() (string, []any) { return c.Base().CanonicalFormat() }

// CanonicalWarnings is NSPredicate.CanonicalWarnings.
func (c *NSCompoundPredicate) CanonicalWarnings() []Warning { return c.Base().CanonicalWarnings() }

// String is NSPredicate.String.
func (c *NSCompoundPredicate) String() string { return c.Base().String() }

// Hash is NSPredicate.Hash.
func (c *NSCompoundPredicate) Hash() uint64 { return c.Base().Hash() }

// Equal is NSPredicate.Equal.
func (c *NSCompoundPredicate) Equal(other Predicate) bool { return c.Base().Equal(other) }

// SameTree is NSPredicate.SameTree.
func (c *NSCompoundPredicate) SameTree(other Predicate) bool { return c.Base().SameTree(other) }

// IsEqual is NSPredicate.IsEqual.
func (c *NSCompoundPredicate) IsEqual(other Predicate) (bool, error) { return c.Base().IsEqual(other) }

// Subclass is NSPredicate.Subclass.
func (c *NSCompoundPredicate) Subclass() (Predicate, error) { return c.Base().Subclass() }

// MarshalJSON is NSPredicate.MarshalJSON.
func (c *NSCompoundPredicate) MarshalJSON() ([]byte, error) { return c.Base().MarshalJSON() }

// MarshalBinary is NSPredicate.MarshalBinary.
func (c *NSCompoundPredicate) MarshalBinary() ([]byte, error) { return c.Base().MarshalBinary() }

// UnmarshalJSON is NSPredicate.UnmarshalJSON for the encoding of a compound predicate, and an error for that of another kind. By convention null changes nothing.
func (c *NSCompoundPredicate) UnmarshalJSON(data []byte) error {
	if string(data) == "null" {
		return nil
	}
	return c.UnmarshalBinary(data)
}

// UnmarshalBinary reads an encoding as UnmarshalJSON does.
func (c *NSCompoundPredicate) UnmarshalBinary(data []byte) error {
	if c == nil {
		return ErrZeroPredicate
	}
	p, err := unmarshalKind(c.NSPredicate, data, "compound")
	if err == nil {
		c.NSPredicate = p
	}
	return err
}

// unmarshalKind is a new predicate from an encoding that says it is of that kind, to take the place of held, which is nil or one that has no parts.
func unmarshalKind(held *NSPredicate, data []byte, kind string) (*NSPredicate, error) {
	if held != nil && held.parts.Load() != nil {
		return nil, errHasParts
	}
	p := new(NSPredicate)
	if err := p.UnmarshalBinary(data); err != nil {
		return nil, err
	}
	if got := p.load().derived.Kind; got != kind {
		return nil, fmt.Errorf("foundation: not an encoded %s predicate: it is a %q predicate", kind, cut(got))
	}
	return p, nil
}

// classOf is p as the class of its kind.
func classOf(p *NSPredicate, kind nodeKind) Predicate {
	switch kind {
	case kindComparison:
		return &NSComparisonPredicate{p}
	case kindCompound:
		return &NSCompoundPredicate{p}
	}
	return p
}

// madeFromParts is a predicate that hasn't been compiled.
func madeFromParts(kind nodeKind, release string, fields ...field) Predicate {
	n := &node{kind: kind, fields: fields, release: release}
	p := new(NSPredicate)
	p.state.Store(&predicate{decoding: make(chan struct{}, 1)})
	n.self = classOf(p, kind)
	p.parts.Store(n)
	return n.self
}

func releaseOf(opts []CompileOption) string {
	var config compileConfig
	for _, opt := range opts {
		opt(&config)
	}
	return config.release
}

// expressionPart is e as a part, so that a nil pointer is a nil part.
func expressionPart(e *NSExpression) any {
	if e == nil {
		return nil
	}
	return e
}

func expressionParts(es []*NSExpression) []any {
	all := make([]any, len(es))
	for i, e := range es {
		all[i] = expressionPart(e)
	}
	return all
}

// predicatePart is p as a part, which is the class of its kind if it has been taken apart. Otherwise it is left for the engine that compiles the whole to read, so that composing predicates needs no engine.
func predicatePart(p Predicate) any {
	base := baseOf(p)
	if base == nil {
		return nil
	}
	if n := base.parts.Load(); n != nil {
		return n.self
	}
	return base
}

// classPart is a part that is a predicate as the class of its kind, for an accessor to return. One that can't be read stays as it is.
func classPart(part any) Predicate {
	p, _ := part.(Predicate)
	if base, ok := part.(*NSPredicate); ok {
		if class, err := base.Subclass(); err == nil {
			return class
		}
	}
	return p
}

func one(part any) field { return field{parts: []any{part}} }

/*
PredicateWithLeftExpression is predicateWithLeftExpression:rightExpression:modifier:type:options:. ForRelease sets the release to behave as.

Numbers that aren't Apple's, and parts that are nil, are kept, and are an error where the predicate is first compiled.
*/
func PredicateWithLeftExpression(left, rightExpression *NSExpression, modifier NSComparisonPredicateModifier, predicateOperatorType NSPredicateOperatorType, options NSComparisonPredicateOptions, opts ...CompileOption) *NSComparisonPredicate {
	// Apple drops them for a BETWEEN
	if predicateOperatorType == NSBetweenPredicateOperatorType {
		options = 0
	}
	return madeFromParts(kindComparison, releaseOf(opts),
		one(expressionPart(left)), one(expressionPart(rightExpression)),
		field{number: uint64(modifier)}, field{number: uint64(predicateOperatorType)}, field{number: uint64(options)},
	).(*NSComparisonPredicate)
}

// CompoundPredicateWithType is initWithType:subpredicates:, for a type that is a variable or a release other than the default, with ForRelease.
func CompoundPredicateWithType(compoundPredicateType NSCompoundPredicateType, subpredicates []Predicate, opts ...CompileOption) *NSCompoundPredicate {
	parts := make([]any, len(subpredicates))
	for i, p := range subpredicates {
		parts[i] = predicatePart(p)
	}
	return madeFromParts(kindCompound, releaseOf(opts), field{number: uint64(compoundPredicateType)}, field{parts: parts}).(*NSCompoundPredicate)
}

// AndPredicateWithSubpredicates is andPredicateWithSubpredicates:.
func AndPredicateWithSubpredicates(subpredicates ...Predicate) *NSCompoundPredicate {
	return CompoundPredicateWithType(NSAndPredicateType, subpredicates)
}

// OrPredicateWithSubpredicates is orPredicateWithSubpredicates:.
func OrPredicateWithSubpredicates(subpredicates ...Predicate) *NSCompoundPredicate {
	return CompoundPredicateWithType(NSOrPredicateType, subpredicates)
}

// NotPredicateWithSubpredicate is notPredicateWithSubpredicate:.
func NotPredicateWithSubpredicate(predicate Predicate) *NSCompoundPredicate {
	return CompoundPredicateWithType(NSNotPredicateType, []Predicate{predicate})
}

func expression(kind nodeKind, fields ...field) *NSExpression {
	e := new(NSExpression)
	e.node.kind, e.node.fields = kind, fields
	return e
}

// ExpressionForConstantValue is expressionForConstantValue:. The error is for a Go value that can't be encoded, as the package comment lists them. The value is copied.
func ExpressionForConstantValue(value any) (*NSExpression, error) {
	var b strings.Builder
	if err := encode(&b, value); err != nil {
		return nil, within("constantValue", err)
	}
	return expression(kindConstantValue, field{text: b.String()}), nil
}

// ExpressionForEvaluatedObject is expressionForEvaluatedObject.
func ExpressionForEvaluatedObject() *NSExpression { return expression(kindEvaluatedObject) }

// ExpressionForVariable is expressionForVariable:, without the $.
func ExpressionForVariable(variable string) *NSExpression {
	return expression(kindVariable, field{text: variable})
}

// ExpressionForKeyPath is expressionForKeyPath:.
func ExpressionForKeyPath(keyPath string) *NSExpression {
	return expression(kindKeyPath, field{text: keyPath})
}

// ExpressionForFunction is expressionForFunction:arguments:, a function of NSPredicate's own such as add:to:.
func ExpressionForFunction(name string, arguments []*NSExpression) *NSExpression {
	return ExpressionForFunctionSelectorName(nil, name, arguments)
}

// ExpressionForFunctionSelectorName is expressionForFunction:selectorName:arguments:, which calls a method of the operand. The method can be valueForKeyPath:, to read a key path from any expression.
func ExpressionForFunctionSelectorName(operand *NSExpression, selectorName string, arguments []*NSExpression) *NSExpression {
	var target field
	if operand != nil {
		target = one(operand)
	}
	// NSPredicate writes it as a FUNCTION, and the key path of a format, which has none here, as one
	var className field
	if operand != nil && selectorName == "valueForKeyPath:" {
		className.text = "NSFunctionExpression"
	}
	return expression(kindFunction, field{text: selectorName}, target, field{parts: expressionParts(arguments)}, className)
}

// ExpressionForAggregate is expressionForAggregate:, a list such as {a, b, 1}.
func ExpressionForAggregate(subexpressions []*NSExpression) *NSExpression {
	return expression(kindAggregate, field{parts: expressionParts(subexpressions)})
}

// ExpressionForSubquery is expressionForSubquery:usingIteratorVariable:predicate:.
func ExpressionForSubquery(collection *NSExpression, iteratorVariable string, predicate Predicate) *NSExpression {
	return expression(kindSubquery, one(expressionPart(collection)), field{text: iteratorVariable}, one(predicatePart(predicate)))
}

// ExpressionForUnionSet is expressionForUnionSet:with:.
func ExpressionForUnionSet(left, right *NSExpression) *NSExpression {
	return expression(kindUnionSet, one(expressionPart(left)), one(expressionPart(right)))
}

// ExpressionForIntersectSet is expressionForIntersectSet:with:.
func ExpressionForIntersectSet(left, right *NSExpression) *NSExpression {
	return expression(kindIntersectSet, one(expressionPart(left)), one(expressionPart(right)))
}

// ExpressionForMinusSet is expressionForMinusSet:with:.
func ExpressionForMinusSet(left, right *NSExpression) *NSExpression {
	return expression(kindMinusSet, one(expressionPart(left)), one(expressionPart(right)))
}

// ExpressionForConditional is expressionForConditional:trueExpression:falseExpression:. Apple added it in Mac OS X 10.11, and a predicate for an older release than 10.6 returns constructor-unavailable. The predicate is for the release of the one that this ends up in, whatever its own.
func ExpressionForConditional(predicate Predicate, trueExpression, falseExpression *NSExpression) *NSExpression {
	return expression(kindConditional, one(predicatePart(predicate)), one(expressionPart(trueExpression)), one(expressionPart(falseExpression)))
}

// ExpressionForAnyKey is expressionForAnyKey. It is for searches with Spotlight, and can't be evaluated.
func ExpressionForAnyKey() *NSExpression { return expression(kindAnyKey) }

// field is the field of that name in a view, or nil if the node's kind has none.
func (n *node) field(name string) *field {
	if n == nil {
		return nil
	}
	for i, info := range nodeKinds[n.kind].fields {
		if info.name == name {
			return &n.fields[i]
		}
	}
	return nil
}

func (n *node) text(name string) string {
	if f := n.field(name); f != nil {
		return f.text
	}
	return ""
}

func (n *node) number(name string) uint64 {
	if f := n.field(name); f != nil {
		return f.number
	}
	return 0
}

func (n *node) expression(name string) *NSExpression {
	if f := n.field(name); f != nil && len(f.parts) == 1 {
		e, _ := f.parts[0].(*NSExpression)
		return e
	}
	return nil
}

func (n *node) expressions(name string) []*NSExpression {
	f := n.field(name)
	if f == nil {
		return nil
	}
	all := make([]*NSExpression, len(f.parts))
	for i, part := range f.parts {
		all[i], _ = part.(*NSExpression)
	}
	return all
}

func (e *NSExpression) parts() *node {
	if e == nil {
		return nil
	}
	return &e.node
}

// ExpressionType is what the expression is, one of Apple's numbers.
func (e *NSExpression) ExpressionType() NSExpressionType {
	n := e.parts()
	if n == nil || n.kind == kindUnnamed {
		return NSExpressionType(n.number("expression_type"))
	}
	return nodeKinds[n.kind].expressionType
}

// ConstantValue is the value of a constant, as the Go types that the package comment lists: integers are int64, reals float64, lists []any, sets NSSet and dictionaries map[string]any. It is the caller's to change.
func (e *NSExpression) ConstantValue() any {
	n := e.parts()
	if n.field("constant_value") == nil {
		return nil
	}
	decoded, err := decodeJSON([]byte(n.text("constant_value")))
	if err != nil {
		return nil
	}
	value, err := decodeValue(decoded)
	if err != nil {
		return nil
	}
	return value
}

// Variable is the name of a variable, or of the one that a SUBQUERY binds.
func (e *NSExpression) Variable() string { return e.parts().text("variable") }

// KeyPath is the path of a key path expression.
func (e *NSExpression) KeyPath() string { return e.parts().text("key_path") }

// Function is the name of a function.
func (e *NSExpression) Function() string { return e.parts().text("function") }

// at is the expression as one of this release, which is a new object only where it isn't one already.
func (e *NSExpression) at(release string) *NSExpression {
	if e == nil || e.node.releaseSet && e.node.release == release {
		return e
	}
	x := expression(e.node.kind, e.node.fields...)
	x.node.release, x.node.releaseSet, x.node.textWarnings = release, true, e.node.textWarnings
	return x
}

// part is an expression that this one is made of, for the release that this one has.
func (e *NSExpression) part(name string) *NSExpression {
	p := e.parts().expression(name)
	if p == nil || !e.node.releaseSet {
		return p
	}
	return p.at(e.node.release)
}

func (e *NSExpression) partList(name string) []*NSExpression {
	all := e.parts().expressions(name)
	if e != nil && e.node.releaseSet {
		for i := range all {
			all[i] = all[i].at(e.node.release)
		}
	}
	return all
}

// Operand is what a function is a method of, or nil for one of NSPredicate's own.
func (e *NSExpression) Operand() *NSExpression { return e.part("operand") }

// Arguments are those of a function.
func (e *NSExpression) Arguments() []*NSExpression { return e.partList("arguments") }

// Collection is what an aggregate or a SUBQUERY has: a []*NSExpression for the first and a *NSExpression for the second.
func (e *NSExpression) Collection() any {
	switch n := e.parts(); {
	case n == nil:
		return nil
	case n.kind == kindAggregate:
		return e.partList("collection")
	case n.kind == kindSubquery:
		return e.part("collection")
	}
	return nil
}

// Predicate is that of a SUBQUERY or a conditional.
func (e *NSExpression) Predicate() Predicate {
	if f := e.parts().field("predicate"); f != nil && len(f.parts) == 1 {
		return classPart(f.parts[0])
	}
	return nil
}

// TrueExpression is that of a conditional.
func (e *NSExpression) TrueExpression() *NSExpression { return e.part("true_expression") }

// FalseExpression is that of a conditional.
func (e *NSExpression) FalseExpression() *NSExpression {
	return e.part("false_expression")
}

// LeftExpression is the left one of a set expression.
func (e *NSExpression) LeftExpression() *NSExpression { return e.part("left_expression") }

// RightExpression is the right one of a set expression.
func (e *NSExpression) RightExpression() *NSExpression {
	return e.part("right_expression")
}

// ClassName is the class of an expression that isn't in Apple's headers. A valueForKeyPath: that was made with its selector has NSFunctionExpression, and any other function has none.
func (e *NSExpression) ClassName() string { return e.parts().text("class_name") }

// Text is the keys or the symbol of an expression whose class isn't in Apple's headers.
func (e *NSExpression) Text() string {
	if n := e.parts(); n != nil && n.kind == kindUnnamed {
		return n.text("text")
	}
	return ""
}

/*
PredicateFormatWarnings are the notes about String, which is the description: text-unconfirmed where no recording shows that NSExpression has that text, and text-differs where it is known to have another one.

One made from others keeps their text-differs. They are nil where there is no text, which then says nothing about it.
*/
func (e *NSExpression) PredicateFormatWarnings() []Warning {
	if e == nil {
		return nil
	}
	ctx := context.Background()
	engine, err := SharedEngine()
	if err != nil {
		return nil
	}
	view, err := viewText(ctx, engine, e)
	if err != nil {
		return nil
	}
	var b strings.Builder
	b.WriteString(`{"view":` + view)
	if writeRelease(&b, e.node.release) != nil {
		return nil
	}
	b.WriteByte('}')
	resp, err := engine.evaluateRequest(ctx, "predicate_format", b.String())
	if err != nil || resp.Error != nil {
		return nil
	}
	found, err := differencesOf(ctx, engine, e)
	if err != nil {
		return nil
	}
	warnings := resp.Warnings
	for _, w := range found {
		if !slices.Contains(warnings, w) {
			warnings = append(warnings, w)
		}
	}
	if len(warnings) == 0 {
		return nil
	}
	return warnings
}

/*
String is description, the text that NSExpression has on the release that the expression was read for, or the default one for one made from parts.

One that has no text is its view (spec/foundation/wire.md, "Views"), and one without a view says why.
*/
func (e *NSExpression) String() string {
	if e == nil {
		return "<no expression>"
	}
	ctx := context.Background()
	view, err := viewText(ctx, nil, e)
	if err != nil {
		return "<no expression: " + cut(err.Error()) + ">"
	}
	engine, err := SharedEngine()
	if err != nil {
		return view
	}
	var b strings.Builder
	b.WriteString(`{"view":` + view)
	if writeRelease(&b, e.node.release) != nil {
		return view
	}
	b.WriteByte('}')
	resp, err := engine.evaluateRequest(ctx, "predicate_format", b.String())
	if err != nil || resp.Error != nil {
		return view
	}
	return resp.Format
}

// MarshalJSON returns the view of the expression, a JSON object, which nothing loads back. Its receiver is a pointer, so encoding/json writes an NSExpression held by value as {}.
func (e *NSExpression) MarshalJSON() ([]byte, error) {
	view, err := viewText(context.Background(), nil, e)
	if err != nil {
		return nil, err
	}
	return []byte(view), nil
}

// Equal is strict equality: the same type of expression with equal parts. The integer 1, the real 1.0 and true are three constants, -0.0 isn't 0.0, and every NaN is as another. It is an extra.
func (e *NSExpression) Equal(other *NSExpression) bool {
	if e == nil || other == nil {
		return e == other
	}
	return equalParts(e, other)
}

// Hash is a hash that is the same for expressions that are Equal, and is the same in every process and binding.
func (e *NSExpression) Hash() uint64 {
	if e == nil || e.node.kind == kindNone {
		return 0
	}
	return hashOf(e)
}

// classNode is the node of a predicate of that kind, or nil. One that a caller has put into the class by hand is read now.
func classNode(p *NSPredicate, kind nodeKind) *node {
	if n, err := p.node(context.Background(), nil); err == nil && n.kind == kind {
		return n
	}
	return nil
}

func (c *NSComparisonPredicate) parts() *node {
	if c == nil {
		return nil
	}
	return classNode(c.NSPredicate, kindComparison)
}

// LeftExpression is leftExpression.
func (c *NSComparisonPredicate) LeftExpression() *NSExpression {
	return c.side("left_expression")
}

// side is one of the expressions, for the release of this predicate, so that it prints as it does in here.
func (c *NSComparisonPredicate) side(name string) *NSExpression {
	n := c.parts()
	if n == nil {
		return nil
	}
	return n.expression(name).at(n.release)
}

// RightExpression is rightExpression.
func (c *NSComparisonPredicate) RightExpression() *NSExpression {
	return c.side("right_expression")
}

// ComparisonPredicateModifier is comparisonPredicateModifier.
func (c *NSComparisonPredicate) ComparisonPredicateModifier() NSComparisonPredicateModifier {
	return NSComparisonPredicateModifier(c.parts().number("comparison_predicate_modifier"))
}

// PredicateOperatorType is predicateOperatorType.
func (c *NSComparisonPredicate) PredicateOperatorType() NSPredicateOperatorType {
	return NSPredicateOperatorType(c.parts().number("predicate_operator_type"))
}

// Options is options.
func (c *NSComparisonPredicate) Options() NSComparisonPredicateOptions {
	return NSComparisonPredicateOptions(c.parts().number("options"))
}

func (c *NSCompoundPredicate) parts() *node {
	if c == nil {
		return nil
	}
	return classNode(c.NSPredicate, kindCompound)
}

// CompoundPredicateType is compoundPredicateType.
func (c *NSCompoundPredicate) CompoundPredicateType() NSCompoundPredicateType {
	return NSCompoundPredicateType(c.parts().number("compound_predicate_type"))
}

// Subpredicates is subpredicates.
func (c *NSCompoundPredicate) Subpredicates() []Predicate {
	f := c.parts().field("subpredicates")
	if f == nil {
		return nil
	}
	all := make([]Predicate, len(f.parts))
	for i, part := range f.parts {
		all[i] = classPart(part)
	}
	return all
}

/*
Subclass returns the predicate as its class: an *NSComparisonPredicate, an *NSCompoundPredicate, or the *NSPredicate itself for TRUEPREDICATE and FALSEPREDICATE. It gives the same one each time.

Apple's parser returns the subclass, so a type switch on what this returns is what one on an NSPredicate is there. A predicate from a format has the shape that NSPredicate gives it on its release, which can be different from how it is written.
*/
func (p *NSPredicate) Subclass() (Predicate, error) {
	n, err := p.node(context.Background(), nil)
	if err != nil {
		return nil, err
	}
	return n.self, nil
}

// Subclass is NSPredicate.Subclass with a context.
func (e *Engine) Subclass(ctx context.Context, p *NSPredicate) (Predicate, error) {
	n, err := p.node(ctx, e)
	if err != nil {
		return nil, err
	}
	return n.self, nil
}

// node is the parts of the predicate, which are read from the core the first time unless it was made from them. A nil engine is the shared one.
func (p *NSPredicate) node(ctx context.Context, e *Engine) (*node, error) {
	if p == nil {
		return nil, errNilNode
	}
	if n := p.parts.Load(); n != nil {
		return n, nil
	}
	c := p.load()
	switch {
	case c == nil:
		return nil, errNilNode
	case c.err != nil:
		return nil, c.err
	}
	if e == nil {
		var err error
		if e, err = SharedEngine(); err != nil {
			return nil, err
		}
	}
	var resp response
	var err error
	if c.decoding != nil {
		// One that was unmarshalled and not yet checked isn't asked for by an id, which it only claims to have.
		resp, err = e.evaluateRequest(ctx, "view", `{"compiled":`+c.encoding+`}`)
	} else {
		resp, err = e.evaluate(ctx, "view", c, "")
	}
	if err != nil {
		return nil, err
	}
	if resp.Error != nil {
		return nil, failure(resp.Error)
	}
	root, err := readView(resp.View, c.release, append(resp.TextWarnings, c.differs...)...)
	if err != nil {
		return nil, err
	}
	read, ok := root.(Predicate)
	if !ok {
		return nil, errors.New("foundation: unreadable response: the view isn't of a predicate")
	}
	n := baseOf(read).parts.Load()
	n.self = classOf(p, n.kind)
	p.parts.CompareAndSwap(nil, n)
	return p.parts.Load(), nil
}

// partNode is the node of a part, which for a predicate that hasn't been taken apart is read with the engine, or with the shared one if that is nil.
func partNode(ctx context.Context, e *Engine, part any) (*node, error) {
	switch x := part.(type) {
	case *NSExpression:
		if x != nil && x.node.kind != kindNone {
			return &x.node, nil
		}
	case Predicate:
		return baseOf(x).node(ctx, e)
	}
	return nil, errNilNode
}

func invalidView(format string, args ...any) error {
	return &Error{Code: CodeViewInvalid, Message: "this isn't the view of a predicate: " + cut(fmt.Sprintf(format, args...)), Phase: "request"}
}

func viewTooLarge() error {
	return &Error{Code: CodeCompiledTooLarge, Message: fmt.Sprintf("this predicate is made of more than %d bytes of parts, and the library reads no more", maxViewBytes), Phase: "request"}
}

// viewText is the view of a predicate or an expression as text. It goes through the nodes without recursion, so no nesting is too deep for it.
func viewText(ctx context.Context, e *Engine, root any) (string, error) {
	type frame struct {
		node     *node
		children []any
		// written are the indexes of the children that are in the text.
		written []int
	}
	enter := func(part any) (*frame, error) {
		n, err := partNode(ctx, e, part)
		if err != nil {
			return nil, err
		}
		f := &frame{node: n}
		for i := range n.fields {
			f.children = append(f.children, n.fields[i].parts...)
		}
		return f, nil
	}
	var b strings.Builder
	b.WriteString(`{"nodes":[`)
	nodes := 0
	first, err := enter(root)
	if err != nil {
		return "", err
	}
	around := []*frame{first}
	for len(around) > 0 {
		top := around[len(around)-1]
		if len(top.written) < len(top.children) {
			child, err := enter(top.children[len(top.written)])
			if err != nil {
				return "", err
			}
			around = append(around, child)
			continue
		}
		around = around[:len(around)-1]
		if nodes > 0 {
			b.WriteByte(',')
		}
		if err := writeNode(&b, top.node, top.written); err != nil {
			return "", err
		}
		if b.Len() > maxViewBytes {
			return "", viewTooLarge()
		}
		if len(around) > 0 {
			parent := around[len(around)-1]
			parent.written = append(parent.written, nodes)
		}
		nodes++
	}
	b.WriteString(`],"root":` + strconv.Itoa(nodes-1) + `}`)
	return b.String(), nil
}

// writeNode writes one node, whose own nodes are at the indexes written.
func writeNode(b *strings.Builder, n *node, written []int) error {
	info := &nodeKinds[n.kind]
	b.WriteString(`{"` + info.name + `":{`)
	next := func() {
		b.WriteString(strconv.Itoa(written[0]))
		written = written[1:]
	}
	for i, f := range info.fields {
		value := &n.fields[i]
		if f.typ == fieldOptionalText && value.text == "" {
			continue
		}
		if i > 0 {
			b.WriteByte(',')
		}
		b.WriteString(`"` + f.name + `":`)
		switch {
		case f.typ.isList():
			b.WriteByte('[')
			for j := range value.parts {
				if j > 0 {
					b.WriteByte(',')
				}
				next()
			}
			b.WriteByte(']')
		case f.typ.isNodes():
			if len(value.parts) == 0 {
				b.WriteString("null")
			} else {
				next()
			}
		case f.typ == fieldText, f.typ == fieldOptionalText:
			if err := writeString(b, value.text); err != nil {
				return within(f.name, err)
			}
		case f.typ == fieldValue:
			b.WriteString(value.text)
		case f.typ == fieldBool:
			b.WriteString(strconv.FormatBool(value.number == 1))
		default:
			b.WriteString(strconv.FormatUint(value.number, 10))
		}
	}
	b.WriteString("}}")
	return nil
}

/*
readView reads a view, and returns its root, which is a *NSExpression or a Predicate. The predicates in it are of the release given.

Whatever the text is, what is wrong with it is an error. Each node has to come before the one that it is a part of, and be a part of only one, and each text and value has to be written as the library writes it.
*/
func readView(view []byte, release string, textWarnings ...Warning) (any, error) {
	if len(view) > maxViewBytes {
		return nil, viewTooLarge()
	}
	var all struct {
		Nodes []map[string]map[string]json.RawMessage `json:"nodes"`
		Root  int                                     `json:"root"`
	}
	if err := json.Unmarshal(view, &all); err != nil {
		return nil, invalidView("%v", err)
	}
	if len(all.Nodes) == 0 || all.Root != len(all.Nodes)-1 {
		return nil, invalidView("the root isn't the last node")
	}
	made := make([]any, len(all.Nodes))
	// used are the nodes that are a part of another.
	used := make([]bool, len(all.Nodes))
	unused := len(all.Nodes)
	for i, written := range all.Nodes {
		if len(written) != 1 {
			return nil, invalidView("node %d doesn't have one kind", i)
		}
		name := slices.Collect(maps.Keys(written))[0]
		kind := kindsByName[name]
		info := &nodeKinds[kind]
		values := written[name]
		if kind == kindNone {
			return nil, invalidView("node %d isn't a %q", i, name)
		}
		fields := make([]field, len(info.fields))
		read := 0
		for j, f := range info.fields {
			raw, ok := values[f.name]
			if !ok && f.typ == fieldOptionalText {
				continue
			}
			read++
			if !ok {
				return nil, invalidView("node %d has no %s", i, f.name)
			}
			part := func(raw []byte) error {
				at, err := strconv.Atoi(string(raw))
				if err != nil || at < 0 || at >= i || used[at] {
					return invalidView("node %d can't have the node %s", i, raw)
				}
				_, isExpression := made[at].(*NSExpression)
				if isExpression != (f.typ < fieldPredicate) {
					return invalidView("node %d has the wrong kind of node as %s", i, f.name)
				}
				used[at], unused = true, unused-1
				fields[j].parts = append(fields[j].parts, made[at])
				return nil
			}
			var err error
			switch {
			case f.typ.isList():
				var items []json.RawMessage
				if json.Unmarshal(raw, &items) != nil || items == nil {
					return nil, invalidView("node %d: %s isn't a list", i, f.name)
				}
				for _, item := range items {
					if err = part(item); err != nil {
						break
					}
				}
			case f.typ.isNodes():
				if f.typ != fieldOptionalExpression || string(raw) != "null" {
					err = part(raw)
				}
			case f.typ == fieldText, f.typ == fieldOptionalText:
				var text string
				var again strings.Builder
				if json.Unmarshal(raw, &text) != nil || f.typ == fieldOptionalText && text == "" || writeString(&again, text) != nil || again.String() != string(raw) {
					err = invalidView("node %d: %s isn't a text", i, f.name)
				}
				fields[j].text = text
			case f.typ == fieldValue:
				if wrong := checkValue(raw); wrong != nil {
					err = invalidView("node %d: %s isn't a value: %v", i, f.name, wrong)
				}
				fields[j].text = string(raw)
			case f.typ == fieldBool:
				switch string(raw) {
				case "true":
					fields[j].number = 1
				case "false":
				default:
					err = invalidView("node %d: %s isn't a boolean", i, f.name)
				}
			default:
				if fields[j].number, err = strconv.ParseUint(string(raw), 10, 64); err != nil {
					err = invalidView("node %d: %s isn't a number", i, f.name)
				}
			}
			if err != nil {
				return nil, err
			}
		}
		if read != len(values) {
			return nil, invalidView("node %d isn't a %q", i, name)
		}
		var n *node
		if info.expression {
			x := expression(kind, fields...)
			x.node.release, x.node.releaseSet = release, true
			made[i], n = x, &x.node
		} else {
			part := madeFromParts(kind, release, fields...)
			made[i], n = part, baseOf(part).parts.Load()
		}
		n.textWarnings = textWarnings
	}
	if unused != 1 {
		return nil, invalidView("a node isn't a part of any other")
	}
	return made[all.Root], nil
}

var errNotWritten = errors.New("it isn't written as this library writes one")

// checkValue says why text isn't a value that is written as this library writes one, and is nil if it is one.
func checkValue(text []byte) error {
	decoded, err := decodeJSON(text)
	if err != nil {
		return err
	}
	value, err := decodeValue(decoded)
	if err != nil {
		return err
	}
	var again strings.Builder
	if encode(&again, value) != nil || !bytes.Equal([]byte(again.String()), withNormalDates(text)) {
		return errNotWritten
	}
	return nil
}

/*
equalParts says whether two nodes are the same (spec/foundation/wire.md, "Equality and hashes of nodes"). A pair that is in many places is compared once, or two that have each of their nodes twice would take forever.

A part that is nil, or can't be read, is only the same as itself.
*/
func equalParts(a, b any) bool {
	left := [][2]any{{a, b}}
	seen := map[[2]*node]bool{}
	for len(left) > 0 {
		pair := left[len(left)-1]
		left = left[:len(left)-1]
		if pair[0] == pair[1] {
			continue
		}
		x, errX := partNode(context.Background(), nil, pair[0])
		y, errY := partNode(context.Background(), nil, pair[1])
		if errX != nil || errY != nil {
			return false
		}
		if x == y || seen[[2]*node{x, y}] {
			continue
		}
		if x.kind != y.kind {
			return false
		}
		seen[[2]*node{x, y}] = true
		for i, f := range nodeKinds[x.kind].fields {
			if f.typ == fieldOptionalText {
				continue
			}
			v, w := &x.fields[i], &y.fields[i]
			// A constant is the text of its value. Texts that differ can be of the same value all the same, where there is a set or a date in them.
			if v.number != w.number || v.text != w.text && !(f.typ == fieldValue && sameValues(v.text, w.text)) || len(v.parts) != len(w.parts) {
				return false
			}
			for j := range v.parts {
				left = append(left, [2]any{v.parts[j], w.parts[j]})
			}
		}
	}
	return true
}

// byBytes says whether a constant of this text can be equal to one of another: the items of a set can be in any order, and a date can be written in several ways. A key of a dictionary can be named like a tag, which only takes longer.
func byBytes(text string) bool {
	return strings.Contains(text, `{"set":`) || strings.Contains(text, `{"date":`)
}

// sameValues says whether two constants whose texts differ are equal all the same.
func sameValues(a, b string) bool {
	if !byBytes(a) || !byBytes(b) {
		return false
	}
	// Both were written by encode or checked by checkValue, so there is no error here.
	x, _ := decodeJSON([]byte(a))
	y, _ := decodeJSON([]byte(b))
	comparedX, _ := valueBytes(nil, nil, x)
	comparedY, _ := valueBytes(nil, nil, y)
	return bytes.Equal(comparedX, comparedY)
}

/*
hashOf is the hash of a node (spec/foundation/wire.md, "Equality and hashes of nodes"), which is kept in it. It goes through the nodes without recursion, each once.

A part that is nil or can't be read counts as absent, and then the hashes above it aren't kept.
*/
func hashOf(root any) uint64 {
	first, err := partNode(context.Background(), nil, root)
	if err != nil {
		return 0
	}
	// done has the hashes of this call, those that aren't kept in their nodes included.
	done := map[*node]uint64{}
	known := func(n *node) (uint64, bool) {
		if kept := n.hash.Load(); kept != nil {
			return *kept, true
		}
		h, ok := done[n]
		return h, ok
	}
	partial := map[*node]bool{}
	left := []*node{first}
	for len(left) > 0 {
		n := left[len(left)-1]
		if _, ok := known(n); ok {
			left = left[:len(left)-1]
			continue
		}
		waiting, whole := false, true
		parts := make([][]uint64, len(n.fields))
		for i := range n.fields {
			for _, part := range n.fields[i].parts {
				child, err := partNode(context.Background(), nil, part)
				if err != nil {
					whole = false
					parts[i] = append(parts[i], 0)
					continue
				}
				h, ok := known(child)
				if !ok {
					waiting = true
					left = append(left, child)
				}
				whole = whole && !partial[child]
				parts[i] = append(parts[i], h)
			}
		}
		if waiting {
			continue
		}
		h := hashOfFields(n, parts)
		done[n] = h
		if whole {
			n.hash.Store(&h)
		} else {
			partial[n] = true
		}
		left = left[:len(left)-1]
	}
	h, _ := known(first)
	return h
}

// hashOfFields is the hash of a node whose own nodes have the hashes parts, field by field.
func hashOfFields(n *node, parts [][]uint64) uint64 {
	h := fnv.New64a()
	info := &nodeKinds[n.kind]
	h.Write([]byte{info.number})
	for i, f := range info.fields {
		switch {
		case f.typ == fieldOptionalText:
		case f.typ.isList():
			hashNumber(h, uint64(len(parts[i])))
			for _, part := range parts[i] {
				hashNumber(h, part)
			}
		case f.typ.isNodes():
			if len(parts[i]) == 0 {
				hashNumber(h, 0)
			} else {
				hashNumber(h, parts[i][0])
			}
		case f.typ == fieldValue:
			// It was written by encode or checked by isValue, so there is no error here.
			value, _ := decodeJSON([]byte(n.fields[i].text))
			_, hashed := valueBytes(nil, nil, value)
			h.Write(hashed)
		case f.typ == fieldText:
			hashText(h, n.fields[i].text)
		case f.typ == fieldBool:
			h.Write([]byte{byte(n.fields[i].number)})
		default:
			hashNumber(h, n.fields[i].number)
		}
	}
	return h.Sum64()
}

func hashNumber(h hash.Hash64, n uint64) {
	h.Write(binary.LittleEndian.AppendUint64(nil, n))
}

func hashText(h hash.Hash64, text string) {
	hashNumber(h, uint64(len(text)))
	h.Write([]byte(text))
}

/*
valueBytes appends what a value is compared by to compared, and what its hash is of to hashed. It takes a value as decodeJSON has it from a view.

The two only differ in a set, where the first has the sorted bytes of the different items and the second the sum of their hashes (spec/foundation/wire.md, "Sets").
*/
func valueBytes(compared, hashed []byte, value any) ([]byte, []byte) {
	both := func(kind byte, rest ...[]byte) {
		compared, hashed = append(compared, kind), append(hashed, kind)
		for _, r := range rest {
			compared, hashed = append(compared, r...), append(hashed, r...)
		}
	}
	number := func(n uint64) []byte { return binary.LittleEndian.AppendUint64(nil, n) }
	switch x := value.(type) {
	case nil:
		both(0)
	case bool:
		if x {
			both(1, []byte{1})
		} else {
			both(1, []byte{0})
		}
	case json.Number:
		n, _ := strconv.ParseInt(string(x), 10, 64)
		both(2, number(uint64(n)))
	case string:
		both(4, number(uint64(len(x))), []byte(x))
	case []any:
		both(7, number(uint64(len(x))))
		for _, item := range x {
			compared, hashed = valueBytes(compared, hashed, item)
		}
	case map[string]any:
		tag, content, err := tagged(x)
		if err != nil {
			break
		}
		text, _ := content.(string)
		switch tag {
		case "real":
			f, _ := strconv.ParseFloat(text, 64)
			bits := math.Float64bits(f)
			if math.IsNaN(f) {
				bits = 0x7ff8000000000000
			}
			both(3, number(bits))
		case "date":
			date := normalDate(text)
			both(5, number(uint64(len(date))), []byte(date))
		case "data":
			data, _ := base64.StdEncoding.DecodeString(text)
			both(6, number(uint64(len(data))), data)
		case "dictionary":
			entries, _ := content.(map[string]any)
			both(8, number(uint64(len(entries))))
			for _, key := range slices.Sorted(maps.Keys(entries)) {
				name := append(number(uint64(len(key))), key...)
				compared, hashed = append(compared, name...), append(hashed, name...)
				compared, hashed = valueBytes(compared, hashed, entries[key])
			}
		case "set":
			items, _ := content.([]any)
			// the different items: what each is hashed as, by what it is compared by
			different := map[string][]byte{}
			for _, item := range items {
				c, h := valueBytes(nil, nil, item)
				different[string(c)] = h
			}
			both(10, number(uint64(len(different))))
			var sum uint64
			for _, key := range slices.Sorted(maps.Keys(different)) {
				compared = append(compared, key...)
				h := fnv.New64a()
				h.Write(different[key])
				sum += h.Sum64()
			}
			hashed = append(hashed, number(sum)...)
		}
	}
	return compared, hashed
}
