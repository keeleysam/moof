package foundation

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"reflect"
	"strings"
	"testing"
	"time"
)

func holds(t *testing.T, object any, format string, args ...any) bool {
	t.Helper()
	p, err := PredicateWithFormat(format, args...)
	if err != nil {
		t.Fatal(err)
	}
	result, err := p.EvaluateWithObject(object)
	if err != nil {
		t.Fatalf("%s: %v", format, err)
	}
	return result
}

func valueOf(t *testing.T, object any, format string, args ...any) any {
	t.Helper()
	e, err := ExpressionWithFormat(format, args...)
	if err != nil {
		t.Fatal(err)
	}
	value, err := e.ExpressionValueWithObject(object, nil)
	if err != nil {
		t.Fatalf("%s: %v", format, err)
	}
	return value
}

func TestASetIsRead(t *testing.T) {
	type name string
	for _, s := range []any{NSSet{1, 2, 1}, map[int]struct{}{1: {}, 2: {}}, map[any]struct{}{1: {}, 2: {}}, &NSSet{2, 1}} {
		object := map[string]any{"s": s}
		for _, format := range []string{"s.@count == 2", "ANY s == 2", "2 IN s"} {
			if !holds(t, object, format) {
				t.Errorf("%T: %s", s, format)
			}
		}
		if !holds(t, object, "s IN {%@}", NSSet{2, 1}) || !holds(t, map[string]any{"x": 1}, "x IN %@", s) || !holds(t, object, "s == %@", s) {
			t.Errorf("%T as an argument", s)
		}
		if holds(t, object, "s == %@", []any{1, 2}) || holds(t, map[string]any{"s": []any{1, 2}}, "s == %@", s) {
			t.Errorf("%T equals a list", s)
		}
		p, err := PredicateWithFormat("$v == s")
		if err != nil {
			t.Fatal(err)
		}
		if ok, err := p.EvaluateWithObject(object, map[string]any{"v": s}); !ok || err != nil {
			t.Errorf("%T as a variable: %v %v", s, ok, err)
		}
		built := PredicateWithLeftExpression(key("s"), constant(t, s), NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0)
		if ok, err := built.EvaluateWithObject(object); !ok || err != nil {
			t.Errorf("%T as a constant: %v %v", s, ok, err)
		}
	}
	if !holds(t, map[string]any{"s": map[name]struct{}{"a": {}}}, `"a" IN s AND s.@count == 1`) {
		t.Error("a map with keys of a named type")
	}
	// a map with any other value is still a dictionary
	if !holds(t, map[string]any{"d": map[string]bool{"a": true}}, "d.a == YES") {
		t.Error("a map of booleans")
	}
}

func TestASetComesBack(t *testing.T) {
	for _, c := range []struct {
		object any
		format string
	}{
		{map[string]any{"s": NSSet{2, 1}}, "s"},
		{map[string]any{"s": NSSet{map[string]any{"k": 2}, map[string]any{"k": 1}}}, "s.k"},
		{map[string]any{"s": map[int]struct{}{1: {}, 2: {}}}, "s"},
	} {
		if value := valueOf(t, c.object, c.format); !reflect.DeepEqual(value, NSSet{int64(1), int64(2)}) {
			t.Errorf("%s: %#v", c.format, value)
		}
	}
	if value := valueOf(t, map[string]any{"x": NSSet{}}, "x"); !reflect.DeepEqual(value, NSSet{}) {
		t.Errorf("empty: %#v", value)
	}
	value := valueOf(t, map[string]any{"x": NSSet{map[string]any{"a": NSSet{}}, NSSet{NSSet{}, 2}}}, "x")
	if !reflect.DeepEqual(value, NSSet{NSSet{int64(2), NSSet{}}, map[string]any{"a": NSSet{}}}) {
		t.Errorf("nested: %#v", value)
	}

	p, err := PredicateWithFormat("a == %@ AND b == $v", NSSet{2, 1})
	if err != nil {
		t.Fatal(err)
	}
	format, args := p.CanonicalFormat()
	if !reflect.DeepEqual(args, []any{NSSet{int64(1), int64(2)}}) {
		t.Errorf("arguments: %#v", args)
	}
	again, err := testEngine(t).PredicateFromCanonical(context.Background(), format, args)
	if err != nil || !again.Equal(p) {
		t.Errorf("%s: %v", format, err)
	}
	substituted, err := p.PredicateWithSubstitutionVariables(map[string]any{"v": NSSet{4, 3}})
	if err != nil {
		t.Fatal(err)
	}
	if _, args = substituted.CanonicalFormat(); !reflect.DeepEqual(args, []any{NSSet{int64(1), int64(2)}, NSSet{int64(3), int64(4)}}) {
		t.Errorf("substituted: %#v", args)
	}
}

func TestSetsInAnyOrderAreOne(t *testing.T) {
	items := []any{"b", "a", 3, 1.5, true, nil, []any{1, 2}, map[string]any{"k": NSSet{1, 2}}}
	var reversed []any
	for _, item := range items {
		reversed = append([]any{item}, reversed...)
	}
	a, b := constant(t, NSSet(items)), constant(t, NSSet(reversed))
	if !a.Equal(b) || a.Hash() != b.Hash() {
		t.Error("constants in another order")
	}
	for _, other := range []any{[]any{1, 2}, NSSet{1, 3}, NSSet{1}} {
		if constant(t, NSSet{1, 2}).Equal(constant(t, other)) {
			t.Errorf("{1, 2} is %v", other)
		}
	}
	if !constant(t, NSSet{1, 1, 2}).Equal(constant(t, NSSet{2, 1})) {
		t.Error("an item that is there twice")
	}
	// a key of a dictionary that is named like the tag is only a key
	if constant(t, map[string]any{"set": []any{1, 2}}).Equal(constant(t, map[string]any{"set": []any{2, 1}})) {
		t.Error("a key named set")
	}
	p, err := PredicateWithFormat("x == %@", NSSet(items))
	if err != nil {
		t.Fatal(err)
	}
	data, err := p.MarshalBinary()
	if err != nil {
		t.Fatal(err)
	}
	var loaded NSPredicate
	if err := loaded.UnmarshalBinary(data); err != nil || !loaded.Equal(p) || loaded.Hash() != p.Hash() {
		t.Errorf("loaded: %v", err)
	}
}

func TestSetEqual(t *testing.T) {
	// Apple's rule, which a predicate goes by
	if !holds(t, map[string]any{"a": NSSet{1}, "b": NSSet{1.0}}, "a == b") {
		t.Error("{1} == {1.0} in a predicate")
	}
	for _, c := range []struct {
		a, b  NSSet
		equal bool
	}{
		{NSSet{1, 2}, NSSet{2, 1, 1}, true},
		{NSSet{1, 2}, NSSet{int64(2), int64(1)}, true},
		{NSSet{[]any{1}, NSSet{2, 3}}, NSSet{NSSet{3, 2}, []any{1}}, true},
		{NSSet{}, nil, true},
		{NSSet{1}, NSSet{1.0}, false},
		{NSSet{1}, NSSet{1, 2}, false},
		{NSSet{make(chan int)}, NSSet{make(chan int)}, false},
	} {
		if c.a.Equal(c.b) != c.equal || c.b.Equal(c.a) != c.equal {
			t.Errorf("%v and %v: %v", c.a, c.b, !c.equal)
		}
	}
}

func TestThePathToAValueStopsAtASet(t *testing.T) {
	for name, s := range map[string]any{"NSSet": NSSet{map[string]any{"k": []any{make(chan int)}}}, "map": map[*[]any]struct{}{{make(chan int)}: {}}} {
		_, err := ExpressionForConstantValue([]any{map[string]any{"x": s}})
		if err == nil || !strings.Contains(err.Error(), `constantValue[0]["x"]: cannot encode`) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

func TestASetThatChangesLater(t *testing.T) {
	s := map[int]struct{}{1: {}, 2: {}}
	p, err := PredicateWithFormat("x == %@", s)
	if err != nil {
		t.Fatal(err)
	}
	c := constant(t, s)
	s[3] = struct{}{}
	if ok, err := p.EvaluateWithObject(map[string]any{"x": NSSet{1, 2}}); !ok || err != nil || !c.Equal(constant(t, NSSet{1, 2})) {
		t.Error(ok, err)
	}
}

func TestSetNesting(t *testing.T) {
	nested := func(levels int) any {
		value := NSSet{}
		for range levels - 1 {
			value = NSSet{value}
		}
		return value
	}
	if !holds(t, map[string]any{"x": nested(60)}, "x != nil") {
		t.Error("60 deep")
	}
	p, _ := PredicateWithFormat("x != nil")
	if _, err := p.EvaluateWithObject(map[string]any{"x": nested(70)}); err == nil {
		t.Error("70 deep")
	}
	loop := NSSet{nil}
	loop[0] = loop
	if _, err := ExpressionForConstantValue(loop); err == nil || !strings.Contains(err.Error(), "nested more than") {
		t.Error(err)
	}
	if _, err := ExpressionForConstantValue(map[string]any{"a": NSSet{make(chan int)}}); err == nil || !strings.Contains(err.Error(), `["a"]`) {
		t.Error(err)
	}
}

func TestNodeEqualityFixtures(t *testing.T) {
	data, err := os.ReadFile("../spec/foundation/nspredicate/fixtures/node-equality.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		ID     string
		A, B   json.RawMessage
		Equal  bool
		Hash_a string
		Hash_b string
	}
	if err := json.Unmarshal(data, &cases); err != nil || len(cases) < 35 {
		t.Fatal(len(cases), err)
	}
	read := func(value json.RawMessage) *NSExpression {
		root, err := readView([]byte(`{"nodes":[{"constant_value":{"constant_value":`+string(value)+`}}],"root":0}`), "27.3")
		if err != nil {
			t.Fatalf("%s: %v", value, err)
		}
		return root.(*NSExpression)
	}
	for _, c := range cases {
		a, b := read(c.A), read(c.B)
		if fmt.Sprintf("%016x %016x", a.Hash(), b.Hash()) != c.Hash_a+" "+c.Hash_b {
			t.Errorf("%s: hashes %016x %016x", c.ID, a.Hash(), b.Hash())
		}
		if a.Equal(b) != c.Equal || b.Equal(a) != c.Equal {
			t.Errorf("%s: equal %v", c.ID, !c.Equal)
		}
	}
}

// A node is compared and hashed by its dates in the library's form, and writes them as they were.
func TestDatesInANode(t *testing.T) {
	same := [][2]string{
		{`{"date":"2026-01-01T02:00:00.500+02:00"}`, `{"date":"2026-01-01T00:00:00.5Z"}`},
		{`{"date":"2026-01-01T05:30:00.123456789+05:30"}`, `{"date":"2026-01-01T00:00:00.123456789Z"}`},
		{`{"date":"2026-01-01T00:00:00.000000000Z"}`, `{"date":"2026-01-01T00:00:00Z"}`},
		{`{"date":"2026-01-01t00:00:00z"}`, `{"date":"2026-01-01T00:00:00Z"}`},
		{`{"date":"2025-12-31T23:00:00-01:00"}`, `{"date":"2026-01-01T00:00:00Z"}`},
		{`{"date":"2024-02-28T23:00:00-02:00"}`, `{"date":"2024-02-29T01:00:00Z"}`},
		{`{"date":"2026-12-31T23:59:60Z"}`, `{"date":"2027-01-01T00:00:00Z"}`},
		{`{"date":"0000-01-01T01:00:00+01:00"}`, `{"date":"0000-01-01T00:00:00Z"}`},
		{`{"date":"0001-01-01T00:00:00+00:01"}`, `{"date":"0000-12-31T23:59:00Z"}`},
		{`{"date":"9999-12-31T22:00:00.9-01:59"}`, `{"date":"9999-12-31T23:59:00.9Z"}`},
		{`[{"date":"2026-01-01T02:00:00.500+02:00"}]`, `[{"date":"2026-01-01T00:00:00.5Z"}]`},
		{`{"dictionary":{"d":{"date":"2026-01-01T02:00:00.500+02:00"}}}`, `{"dictionary":{"d":{"date":"2026-01-01T00:00:00.5Z"}}}`},
		{`{"set":[{"date":"2026-01-01T02:00:00.500+02:00"},{"date":"2026-01-01T00:00:00.5Z"}]}`, `{"set":[{"date":"2026-01-01T00:00:00.5Z"}]}`},
	}
	different := [][2]string{
		{`{"date":"2026-01-01T01:00:00.123456789+01:00"}`, `{"date":"2026-01-01T00:00:00.123456788Z"}`},
		{`{"date":"2026-01-01T00:00:00+01:00"}`, `{"date":"2026-01-01T00:00:00Z"}`},
		{`{"dictionary":{"date":"2026-01-01T02:00:00+02:00"}}`, `{"dictionary":{"date":"2026-01-01T00:00:00Z"}}`},
	}
	read := func(value string) *NSExpression {
		root, err := readView([]byte(`{"nodes":[{"constant_value":{"constant_value":`+value+`}}],"root":0}`), "27.3")
		if err != nil {
			t.Fatalf("%s: %v", value, err)
		}
		return root.(*NSExpression)
	}
	for _, pairs := range []struct {
		pairs [][2]string
		equal bool
	}{{same, true}, {different, false}} {
		for _, pair := range pairs.pairs {
			x, y := read(pair[0]), read(pair[1])
			if x.Equal(y) != pairs.equal || y.Equal(x) != pairs.equal || (x.Hash() == y.Hash()) != pairs.equal {
				t.Errorf("%s and %s: %v", pair[0], pair[1], !pairs.equal)
			}
			if view, err := x.MarshalJSON(); err != nil || !strings.Contains(string(view), pair[0]) {
				t.Errorf("%s: written as %s (%v)", pair[0], view, err)
			}
		}
	}
	fine := read(`{"date":"2026-01-01T02:00:00.123456789+02:00"}`)
	if value, ok := fine.ConstantValue().(time.Time); !ok || !value.Equal(time.Date(2026, 1, 1, 0, 0, 0, 123456789, time.UTC)) {
		t.Errorf("%v", fine.ConstantValue())
	}
}
