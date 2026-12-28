package foundation

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"
)

func key(path string) *NSExpression { return ExpressionForKeyPath(path) }

func constant(t testing.TB, v any) *NSExpression {
	t.Helper()
	e, err := ExpressionForConstantValue(v)
	if err != nil {
		t.Fatal(err)
	}
	return e
}

// compare is a direct comparison with no options, which is what most tests want.
func compare(left *NSExpression, op NSPredicateOperatorType, right *NSExpression, opts ...CompileOption) *NSComparisonPredicate {
	return PredicateWithLeftExpression(left, right, NSDirectPredicateModifier, op, 0, opts...)
}

func equalTo(left, right *NSExpression, opts ...CompileOption) *NSComparisonPredicate {
	return compare(left, NSEqualToPredicateOperatorType, right, opts...)
}

func parsed(t testing.TB, format string, args ...any) *NSPredicate {
	t.Helper()
	p, err := PredicateWithFormat(format, args...)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

func subclass(t testing.TB, p *NSPredicate) Predicate {
	t.Helper()
	s, err := p.Subclass()
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func answers(t *testing.T, p Predicate, object any) bool {
	t.Helper()
	ok, err := p.EvaluateWithObject(object)
	if err != nil {
		t.Fatal(err)
	}
	return ok
}

// same checks that two predicates are equal by every way there is of asking.
func same(t *testing.T, a, b Predicate) {
	t.Helper()
	if !a.Equal(b) || !b.Equal(a) || a.Hash() != b.Hash() {
		t.Errorf("%v and %v should be equal, hashes %x and %x", a, b, a.Hash(), b.Hash())
	}
}

func different(t *testing.T, a, b Predicate) {
	t.Helper()
	if a.Equal(b) || b.Equal(a) {
		t.Errorf("%v and %v shouldn't be equal", a, b)
	}
}

func sameExpression(t *testing.T, a, b *NSExpression) {
	t.Helper()
	if !a.Equal(b) || !b.Equal(a) || a.Hash() != b.Hash() {
		t.Errorf("expressions of types %v and %v should be equal, hashes %x and %x", a.ExpressionType(), b.ExpressionType(), a.Hash(), b.Hash())
	}
}

/*
Every view of the fixtures is read, written again as it was, hashed, and compared with itself read again and with the one before it.
*/
func TestEveryViewOfTheFixtures(t *testing.T) {
	f, err := os.Open(filepath.Join("..", "spec", "foundation", "nspredicate", "fixtures", "view.ndjson"))
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	lines := bufio.NewScanner(f)
	lines.Buffer(nil, 64<<20)
	views := 0
	var before any
	var beforeText string
	kinds := map[nodeKind]bool{}
	for lines.Scan() {
		var line struct{ ID, Request, Response, Hash string }
		if err := json.Unmarshal(lines.Bytes(), &line); err != nil {
			t.Fatal(err)
		}
		if line.Hash == "" {
			continue
		}
		holder := line.Response
		if !strings.HasPrefix(holder, `{"view":`) {
			var call struct{ Request string }
			if err := json.Unmarshal([]byte(line.Request), &call); err != nil {
				t.Fatal(err)
			}
			holder = call.Request
		}
		rest, ok := strings.CutPrefix(holder, `{"view":`)
		if !ok {
			t.Fatalf("%s: no view", line.ID)
		}
		var view json.RawMessage
		if err := json.NewDecoder(strings.NewReader(rest)).Decode(&view); err != nil {
			t.Fatalf("%s: %v", line.ID, err)
		}
		one, err := readView(view, "")
		if err != nil {
			t.Fatalf("%s: %v", line.ID, err)
		}
		again, _ := readView(view, "")
		text, err := viewText(context.Background(), nil, one)
		if err != nil || text != string(view) {
			t.Fatalf("%s: %v\n got %s\nwant %s", line.ID, err, text, view)
		}
		if got := fmt.Sprintf("%016x", hashOf(one)); got != line.Hash {
			t.Errorf("%s: hash %s, want %s", line.ID, got, line.Hash)
		}
		if !equalParts(one, again) {
			t.Errorf("%s: isn't equal to itself", line.ID)
		}
		if before != nil && beforeText != text && equalParts(one, before) {
			t.Errorf("%s: is equal to %s", line.ID, beforeText)
		}
		before, beforeText = one, text
		var all struct{ Nodes []map[string]json.RawMessage }
		if err := json.Unmarshal(view, &all); err != nil {
			t.Fatal(err)
		}
		for _, n := range all.Nodes {
			for name := range n {
				kinds[kindsByName[name]] = true
			}
		}
		views++
	}
	if err := lines.Err(); err != nil {
		t.Fatal(err)
	}
	if views <= 1300 || len(kinds) != len(nodeKinds)-1 || t.Failed() {
		t.Errorf("%d views, %d of %d kinds", views, len(kinds), len(nodeKinds)-1)
	}
}

func TestAViewFromAStranger(t *testing.T) {
	const self = `{"evaluated_object":{}}`
	not := func(i int) string {
		return fmt.Sprintf(`{"compound":{"compound_predicate_type":0,"subpredicates":[%d]}}`, i)
	}
	view := func(root int, nodes ...string) string {
		return fmt.Sprintf(`{"nodes":[%s],"root":%d}`, strings.Join(nodes, ","), root)
	}
	compared := func(left, right int) string {
		return fmt.Sprintf(`{"comparison":{"left_expression":%d,"right_expression":%d,"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0}}`, left, right)
	}
	yes := `{"constant":{"value":true}}`
	for name, text := range map[string]string{
		"not JSON":                      `{`,
		"no nodes":                      view(0),
		"a node naming itself":          view(0, not(0)),
		"a node naming a later":         view(1, not(1), yes),
		"a negative index":              view(1, yes, not(-1)),
		"two parents":                   view(1, self, compared(0, 0)),
		"a node without a parent":       view(1, yes, yes),
		"a root that isn't last":        view(0, yes, not(0)),
		"an unknown kind":               view(0, `{"nonsense":{}}`),
		"two kinds":                     view(0, `{"constant":{"value":true},"evaluated_object":{}}`),
		"a field missing":               view(0, `{"constant":{}}`),
		"a field too many":              view(0, `{"constant":{"value":true,"other":1}}`),
		"a field of another type":       view(0, `{"constant":{"value":1}}`),
		"an expression for a predicate": view(1, self, not(0)),
		"a predicate for an expression": view(2, yes, self, compared(0, 1)),
		"half a surrogate pair":         view(0, `{"variable":{"variable":"\ud800"}}`),
		"half a pair in a value":        view(0, `{"constant_value":{"constant_value":["\udc00"]}}`),
		"a value with no such tag":      view(0, `{"constant_value":{"constant_value":{"bag":[]}}}`),
		"a value too deep":              view(0, `{"constant_value":{"constant_value":`+strings.Repeat("[", 100_000)+strings.Repeat("]", 100_000)+`}}`),
		"a huge view":                   view(0, `{"variable":{"variable":"`+strings.Repeat("a", maxViewBytes)+`"}}`),
	} {
		root, err := readView([]byte(text), "")
		if !errors.Is(err, ErrViewInvalid) && !errors.Is(err, ErrCompiledTooLarge) {
			t.Errorf("%s: %v, %v", name, root, err)
		}
	}

	// a deep one is read, written and compared without recursion
	nodes := []string{yes}
	for i := range 100_000 {
		nodes = append(nodes, not(i))
	}
	text := view(len(nodes)-1, nodes...)
	one, err := readView([]byte(text), "")
	if err != nil {
		t.Fatal(err)
	}
	other, _ := readView([]byte(text), "")
	again, err := viewText(context.Background(), nil, one)
	if err != nil || again != text || !equalParts(one, other) || hashOf(one) != hashOf(other) {
		t.Error("a deep view", err)
	}
}

// The example of a predicate made both ways.
func TestTheSamePredicateTwice(t *testing.T) {
	p := parsed(t, "age >= 18 AND name BEGINSWITH[c] 'a'")
	q := AndPredicateWithSubpredicates(
		compare(key("age"), NSGreaterThanOrEqualToPredicateOperatorType, constant(t, 18)),
		PredicateWithLeftExpression(key("name"), constant(t, "a"), NSDirectPredicateModifier, NSBeginsWithPredicateOperatorType, NSCaseInsensitivePredicateOption),
	)
	compound, ok := subclass(t, p).(*NSCompoundPredicate)
	if !ok {
		t.Fatalf("%T", subclass(t, p))
	}
	for _, x := range []*NSCompoundPredicate{compound, q} {
		if x.CompoundPredicateType() != NSAndPredicateType || len(x.Subpredicates()) != 2 {
			t.Fatalf("%v", x)
		}
	}
	for i, sub := range compound.Subpredicates() {
		a, b := sub.(*NSComparisonPredicate), q.Subpredicates()[i].(*NSComparisonPredicate)
		if a.ComparisonPredicateModifier() != b.ComparisonPredicateModifier() || a.PredicateOperatorType() != b.PredicateOperatorType() || a.Options() != b.Options() {
			t.Error(i, a, b)
		}
		sameExpression(t, a.LeftExpression(), b.LeftExpression())
		sameExpression(t, a.RightExpression(), b.RightExpression())
	}
	for _, object := range []map[string]any{{"age": 20, "name": "Anna"}, {"age": 17, "name": "Anna"}, {"age": 20, "name": "Bo"}} {
		if answers(t, p, object) != answers(t, q, object) {
			t.Error(object)
		}
	}
	for _, pair := range [][2]Predicate{{p, q}, {q, p}} {
		isEqual, err := pair[0].Base().IsEqual(pair[1])
		if err != nil || !isEqual || !pair[0].Base().SameTree(pair[1]) {
			t.Error(isEqual, err)
		}
	}
	different(t, p, q)
	different(t, compound, q)
	same(t, p, compound)
	if a, b := p.String(), q.String(); a != b {
		t.Error(a, b)
	}
}

func TestEveryPartOfAFormat(t *testing.T) {
	not := subclass(t, parsed(t, "NONE a.b[0] IN[cd] {$x, SELF, SUBQUERY(l, $y, $y.k == uppercase:('a'))}")).(*NSCompoundPredicate)
	if not.CompoundPredicateType() != NSNotPredicateType {
		t.Fatal(not.CompoundPredicateType())
	}
	inner := not.Subpredicates()[0].(*NSComparisonPredicate)
	if inner.ComparisonPredicateModifier() != NSAnyPredicateModifier || inner.Options() != 3 {
		t.Error(inner.ComparisonPredicateModifier(), inner.Options())
	}
	left := inner.LeftExpression()
	if left.ExpressionType() != NSFunctionExpressionType || left.Function() != "valueForKeyPath:" {
		t.Error(left.ExpressionType(), left.Function())
	}
	sameExpression(t, left.Operand(), key("a"))
	items := inner.RightExpression().Collection().([]*NSExpression)
	sameExpression(t, items[0], ExpressionForVariable("x"))
	sameExpression(t, items[1], ExpressionForEvaluatedObject())
	subquery := items[2]
	sameExpression(t, subquery.Collection().(*NSExpression), key("l"))
	if subquery.Variable() != "y" {
		t.Error(subquery.Variable())
	}
	compared := subquery.Predicate().(*NSComparisonPredicate)
	specifier := compared.LeftExpression().Arguments()[0]
	if specifier.ClassName() != "NSKeyPathSpecifierExpression" || specifier.Text() != "k" || specifier.ExpressionType() != 10 {
		t.Error(specifier.ClassName(), specifier.Text(), specifier.ExpressionType())
	}
	if right := compared.RightExpression(); right.Function() != "uppercase:" || right.Operand() != nil {
		t.Error(right.Function(), right.Operand())
	}
	// an accessor that the type doesn't have, where Apple's raise
	e := key("a")
	if e.ConstantValue() != nil || e.Variable() != "" || e.Function() != "" || e.Operand() != nil || e.Arguments() != nil || e.Collection() != nil || e.Predicate() != nil || e.TrueExpression() != nil || e.FalseExpression() != nil || e.LeftExpression() != nil || e.RightExpression() != nil || e.ClassName() != "" || e.Text() != "" {
		t.Error("a key path has more than a key path")
	}
	built := NotPredicateWithSubpredicate(inner)
	if isEqual, err := built.IsEqual(not); err != nil || !isEqual {
		t.Error(isEqual, err)
	}
}

func TestTheClassSaysWhatAPredicateIs(t *testing.T) {
	for format, want := range map[string]string{"a == 1": "*foundation.NSComparisonPredicate", "NOT a == 1": "*foundation.NSCompoundPredicate", "TRUEPREDICATE": "*foundation.NSPredicate"} {
		p := parsed(t, format)
		moved, err := p.WithRelease("15.5")
		if err != nil {
			t.Fatal(err)
		}
		filled, err := p.PredicateWithSubstitutionVariables(map[string]any{})
		if err != nil {
			t.Fatal(err)
		}
		for _, q := range []*NSPredicate{p, moved, filled, reloaded(t, p)} {
			s := subclass(t, q)
			if got := fmt.Sprintf("%T", s); got != want || s.Base() != q || subclass(t, q) != s {
				t.Error(format, got)
			}
		}
	}
	// 10.4 has two comparisons for a BETWEEN
	old, err := parsed(t, "a BETWEEN {1, 2}").WithRelease("10.4.11")
	if err != nil {
		t.Fatal(err)
	}
	if _, ok := subclass(t, old).(*NSCompoundPredicate); !ok {
		t.Errorf("%T", subclass(t, old))
	}
}

func TestSetExpressionsConditionalsAndAnyKey(t *testing.T) {
	one := equalTo(key("a"), constant(t, 1))
	data := map[string]any{"a": 1, "l": []any{1, 2}, "r": []any{2, 3}}
	union := ExpressionForUnionSet(key("l"), key("r"))
	intersect := ExpressionForIntersectSet(key("l"), key("r"))
	minus := ExpressionForMinusSet(key("l"), key("r"))
	conditional := ExpressionForConditional(one, constant(t, 2), constant(t, 3))
	anyKey := ExpressionForAnyKey()
	for text, built := range map[string]*NSExpression{"l UNION r": union, "l INTERSECT r": intersect, "l MINUS r": minus, "TERNARY(a == 1, 2, 3)": conditional, "ANYKEY": anyKey} {
		read, err := ExpressionWithFormat(text)
		if err != nil {
			t.Fatal(text, err)
		}
		sameExpression(t, built, read)
		if built.String() != text || built.ExpressionType() != read.ExpressionType() {
			t.Error(built, built.ExpressionType(), read.ExpressionType())
		}
		if isEqual, err := equalTo(built, key("a")).IsEqual(parsed(t, text+" == a")); !isEqual || err != nil {
			t.Error(text, isEqual, err)
		}
		value, err := built.ExpressionValueWithObject(data, nil)
		want, wantErr := read.ExpressionValueWithObject(data, nil)
		if text == "ANYKEY" {
			if !isLibraryError(err, CodeAnyKey) || !isLibraryError(wantErr, CodeAnyKey) {
				t.Error(err, wantErr)
			}
		} else if err != nil || wantErr != nil || !reflect.DeepEqual(value, want) {
			t.Error(text, value, err, want, wantErr)
		}
	}
	sets := map[*NSExpression]*NSExpression{
		union:     ExpressionForUnionSet(union.LeftExpression(), union.RightExpression()),
		intersect: ExpressionForIntersectSet(intersect.LeftExpression(), intersect.RightExpression()),
		minus:     ExpressionForMinusSet(minus.LeftExpression(), minus.RightExpression()),
	}
	for built, again := range sets {
		sameExpression(t, equalTo(built, key("a")).LeftExpression(), again)
	}
	for _, a := range []struct{ a, want int }{{1, 2}, {0, 3}} {
		if got, err := conditional.ExpressionValueWithObject(map[string]any{"a": a.a}, nil); err != nil || fmt.Sprint(got) != fmt.Sprint(a.want) {
			t.Error(got, err)
		}
	}
	read := equalTo(conditional, key("a")).LeftExpression()
	same(t, read.Predicate(), one)
	sameExpression(t, read.TrueExpression(), constant(t, 2))
	sameExpression(t, read.FalseExpression(), constant(t, 3))
	sameExpression(t, ExpressionForConditional(read.Predicate(), read.TrueExpression(), read.FalseExpression()), conditional)
	if union.Predicate() != nil || conditional.LeftExpression() != nil || anyKey.Collection() != nil {
		t.Error("a part that the type doesn't have")
	}
	for name, e := range map[string]*NSExpression{
		"union":       ExpressionForUnionSet(nil, key("r")),
		"intersect":   ExpressionForIntersectSet(key("l"), nil),
		"minus":       ExpressionForMinusSet(&NSExpression{}, key("r")),
		"conditional": ExpressionForConditional(nil, key("l"), key("r")),
	} {
		if _, err := equalTo(e, key("a")).EvaluateWithObject(data); !errors.Is(err, ErrZeroPredicate) {
			t.Error(name, err)
		}
	}
}

func TestOlderReleasesOfTheFormsMadeFromParts(t *testing.T) {
	union := ExpressionForUnionSet(key("l"), key("r"))
	conditional := ExpressionForConditional(equalTo(key("a"), constant(t, 1)), constant(t, 2), constant(t, 3))
	for _, c := range []struct {
		e       *NSExpression
		release string
		works   bool
	}{{union, "10.4.11", false}, {union, "10.5.8", true}, {conditional, "10.5.8", false}, {conditional, "10.6.8", true}} {
		p := equalTo(key("a"), c.e, ForRelease(c.release))
		_, err := p.EvaluateWithObject(map[string]any{"a": 1, "l": []any{}, "r": []any{}})
		if (c.works && err != nil) || (!c.works && !isLibraryError(err, CodeConstructorUnavailable)) {
			t.Error(c.e, c.release, err)
		}
	}
}

func TestAnAssignmentIsReadPrintedAndCompared(t *testing.T) {
	var made [3]*NSExpression
	for i, format := range []string{"$x := 5", "$x := 5", "$x := 6"} {
		var err error
		if made[i], err = ExpressionWithFormat(format); err != nil {
			t.Fatal(err)
		}
	}
	sameExpression(t, made[0], made[1])
	if made[0].Equal(made[2]) {
		t.Error("5 and 6")
	}
	if made[0].String() != "$x := 5" || made[0].ExpressionType() != 12 || made[0].ClassName() != "NSVariableAssignmentExpression" || made[0].Text() != "$x := 5" {
		t.Error(made[0], made[0].ExpressionType(), made[0].ClassName(), made[0].Text())
	}
	_, value := made[0].ExpressionValueWithObject(nil, nil)
	_, evaluated := equalTo(key("a"), made[0]).EvaluateWithObject(nil)
	for _, err := range []error{value, evaluated} {
		if !isLibraryError(err, CodeViewNotModelled) || !strings.Contains(err.Error(), "$x := 5") {
			t.Error(err)
		}
	}
}

func TestEveryConstructor(t *testing.T) {
	items := ExpressionForAggregate([]*NSExpression{constant(t, 1), key("b"), ExpressionForVariable("v")})
	above := ExpressionForSubquery(items, "x", compare(ExpressionForVariable("x"), NSGreaterThanPredicateOperatorType, constant(t, 1)))
	p := equalTo(ExpressionForFunction("count:", []*NSExpression{above}), ExpressionForFunction("add:to:", []*NSExpression{constant(t, 1), constant(t, 1)}))
	if format, args := p.CanonicalFormat(); format != "count:(SUBQUERY({1, b, $v}, $x, $x > 1)) == 1 + 1" || len(args) != 0 {
		t.Error(format, args)
	}
	if ok, err := p.EvaluateWithObject(map[string]any{"b": 2}, map[string]any{"v": 3}); !ok || err != nil {
		t.Error(ok, err)
	}
	length := ExpressionForFunctionSelectorName(ExpressionForVariable("v"), "valueForKeyPath:", []*NSExpression{constant(t, "a.length")})
	sameExpression(t, length.Operand(), ExpressionForVariable("v"))
	if ok, err := equalTo(length, constant(t, 3)).EvaluateWithObject(nil, map[string]any{"v": map[string]any{"a": "abc"}}); !ok || err != nil {
		t.Error(ok, err)
	}
	same(t, CompoundPredicateWithType(NSOrPredicateType, []Predicate{p}), OrPredicateWithSubpredicates(p))
	if _, err := equalTo(ExpressionForFunction("nonsense:", []*NSExpression{constant(t, 1)}), constant(t, 1)).EvaluateWithObject(nil); !errors.Is(err, ErrViewInvalid) {
		t.Error(err)
	}
}

func TestCompoundsThatNoFormatHas(t *testing.T) {
	a := map[string]any{"a": 1}
	if !answers(t, AndPredicateWithSubpredicates(), a) || answers(t, OrPredicateWithSubpredicates(), a) || !answers(t, AndPredicateWithSubpredicates(equalTo(key("a"), constant(t, 1))), a) {
		t.Error("answers")
	}
	p := CompoundPredicateWithType(NSAndPredicateType, []Predicate{OrPredicateWithSubpredicates()}, ForRelease("27.3"))
	if format, _ := p.CanonicalFormat(); format != "FALSEPREDICATE" {
		t.Error(format)
	}
	if w := p.CanonicalWarnings(); len(w) != 1 || w[0].Code != string(CodeCanonicalApproximate) || len(p.Warnings()) != 0 {
		t.Error(w, p.Warnings())
	}
	if w := parsed(t, "a == 1").CanonicalWarnings(); w != nil {
		t.Error(w)
	}
	old, err := p.WithRelease("12.7.6")
	if err != nil {
		t.Fatal(err)
	}
	if w := old.Warnings(); len(w) != 0 {
		t.Error(w)
	}
	if _, err := CompoundPredicateWithType(NSNotPredicateType, nil).EvaluateWithObject(nil); !errors.Is(err, ErrNotWithoutPredicate) {
		t.Error(err)
	}
	// a NOT of several answers for the first
	several := CompoundPredicateWithType(NSNotPredicateType, []Predicate{equalTo(key("a"), constant(t, 2)), equalTo(key("a"), constant(t, 1))})
	if w := several.Warnings(); !answers(t, several, a) || len(w) != 1 || w[0].Code != string(CodeNotIgnoresPredicates) {
		t.Error(several, w)
	}
	if format, _ := several.CanonicalFormat(); format != "NOT a == 2" || len(several.CanonicalWarnings()) != 1 {
		t.Error(format, several.CanonicalWarnings())
	}
	contains := compare(key("a"), NSContainsPredicateOperatorType, constant(t, "b"), ForRelease("10.4.11"))
	if _, err := contains.EvaluateWithObject(nil); !errors.Is(err, ErrConstructorUnavailable) || contains.Release() != "" || contains.String() == "" {
		t.Error(err, contains.Release())
	}
	old9 := equalTo(key("a"), constant(t, 1), ForRelease("10.9"))
	if !strings.HasPrefix(old9.Release(), "10.9.5") {
		t.Error(old9.Release())
	}
	inside := subclass(t, parsed(t, "NOT a == 1").Base()).(*NSCompoundPredicate).Subpredicates()[0].Base()
	if inside.Release() != parsed(t, "a == 1").Release() {
		t.Error(inside.Release())
	}
}

func TestPartsInAnotherOrder(t *testing.T) {
	p := subclass(t, parsed(t, "(a == 1 OR b == 2) AND (c == 3 OR d == 4)")).(*NSCompoundPredicate)
	first, second := p.Subpredicates()[0].(*NSCompoundPredicate), p.Subpredicates()[1]
	q := OrPredicateWithSubpredicates(second, first.Subpredicates()[1], second)
	for _, c := range []struct {
		b, c int
		want bool
	}{{0, 0, false}, {2, 0, true}, {0, 3, true}} {
		if answers(t, q, map[string]any{"a": 0, "b": c.b, "c": c.c, "d": 0}) != c.want {
			t.Error(c)
		}
	}
	if format, _ := q.CanonicalFormat(); format != "(c == 3 OR d == 4) OR b == 2 OR (c == 3 OR d == 4)" {
		t.Error(format)
	}
	// a parsed one that hasn't been taken apart goes in as its class
	outer := NotPredicateWithSubpredicate(parsed(t, "a == 1"))
	if _, ok := outer.Subpredicates()[0].(*NSComparisonPredicate); !ok {
		t.Errorf("%T", outer.Subpredicates()[0])
	}
}

func TestListsAreCopies(t *testing.T) {
	items := []*NSExpression{key("a"), key("b")}
	e := ExpressionForAggregate(items)
	items[0] = key("z")
	e.Collection().([]*NSExpression)[1] = key("z")
	sameExpression(t, e, ExpressionForAggregate([]*NSExpression{key("a"), key("b")}))
	f := ExpressionForFunction("sum:", items)
	f.Arguments()[0] = nil
	items[1] = nil
	if f.Arguments()[0] == nil || f.Arguments()[1] == nil {
		t.Error("the arguments changed")
	}
	subs := []Predicate{equalTo(key("a"), constant(t, 1))}
	c := AndPredicateWithSubpredicates(subs...)
	subs[0] = nil
	c.Subpredicates()[0] = nil
	if c.Subpredicates()[0] == nil {
		t.Error("the subpredicates changed")
	}
	values := []any{1, []any{2}, time.Unix(0, 0).UTC(), []byte{1}}
	k := constant(t, values)
	values[1].([]any)[0] = 3
	values[3].([]byte)[0] = 2
	read := k.ConstantValue().([]any)
	read[0] = 9
	read[3].([]byte)[0] = 9
	want := []any{int64(1), []any{int64(2)}, time.Unix(0, 0).UTC(), []byte{1}}
	if got := k.ConstantValue(); !reflect.DeepEqual(got, want) {
		t.Errorf("%#v", got)
	}
}

func TestEqualityOfExpressionsIsStrict(t *testing.T) {
	values := []any{1, 1.0, true, "1", nil, math.NaN(), math.Copysign(0, -1), 0.0, 0, []any{1}, []any{1.0}, map[string]any{"a": 1}, map[string]any{"a": 1.0}, []byte("1"), int64(1 << 53), int64(1<<53 + 1), time.Unix(0, 0), time.Unix(0, 1)}
	var all []*NSExpression
	for _, v := range values {
		all = append(all, constant(t, v))
	}
	all = append(all, key("1"), ExpressionForVariable("1"), ExpressionForAggregate([]*NSExpression{constant(t, 1)}))
	hashes := map[uint64]bool{}
	for i, a := range all {
		hashes[a.Hash()] = true
		for j, b := range all {
			if a.Equal(b) != (i == j) {
				t.Error(i, j)
			}
		}
	}
	if len(hashes) != len(all) {
		t.Error("hashes", len(hashes), len(all))
	}
	sameExpression(t, constant(t, math.NaN()), constant(t, math.Float64frombits(0xfff8000000000001)))
	sameExpression(t, constant(t, map[string]any{"a": 1, "": 2, "10": 3, "9": 4}), constant(t, map[string]any{"9": 4, "10": 3, "": 2, "a": 1}))
	for _, n := range []int64{math.MinInt64, math.MaxInt64, 1<<53 + 1} {
		if got := constant(t, n).ConstantValue(); got != n {
			t.Error(n, got)
		}
		right := subclass(t, parsed(t, "a == %@", n)).(*NSComparisonPredicate).RightExpression()
		sameExpression(t, right, constant(t, n))
	}
	when := time.Date(0, 1, 1, 0, 0, 0, 1, time.UTC)
	sameExpression(t, subclass(t, parsed(t, "a == %@", when)).(*NSComparisonPredicate).RightExpression(), constant(t, when))
	odd := "<&>\u2028\u2029\x00\x1f\x7f\b\f\n\r\t\"\\😀"
	sameExpression(t, subclass(t, parsed(t, "a == %@", odd)).(*NSComparisonPredicate).RightExpression(), constant(t, odd))
	sameExpression(t, subclass(t, parsed(t, "%K == 1", KeyPath(odd))).(*NSComparisonPredicate).LeftExpression(), key(odd))
	if _, err := ExpressionForConstantValue(struct{}{}); err == nil {
		t.Error("a struct")
	}
}

func TestEqualityOfBuiltPredicates(t *testing.T) {
	a, b := equalTo(key("a"), constant(t, 1)), equalTo(key("a"), constant(t, 1))
	same(t, a, b)
	different(t, a, equalTo(key("a"), constant(t, 1.0)))
	if isEqual, err := a.IsEqual(equalTo(key("a"), constant(t, 1.0))); err != nil || !isEqual {
		t.Error(isEqual, err)
	}
	moved, err := a.WithRelease("")
	if err != nil {
		t.Fatal(err)
	}
	same(t, reloaded(t, a.Base()), a)
	same(t, moved, a)
	// loaded, and not yet read by a core
	var loaded, again NSPredicate
	data, err := json.MarshalIndent(a, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range []*NSPredicate{&loaded, &again} {
		if err := p.UnmarshalJSON(data); err != nil {
			t.Fatal(err)
		}
	}
	same(t, &loaded, a)
	same(t, &loaded, &again)
	old := equalTo(key("a"), constant(t, 1), ForRelease("10.9"))
	same(t, reloaded(t, old.Base()), old)
	moved, err = a.WithRelease("10.9")
	if err != nil {
		t.Fatal(err)
	}
	same(t, moved, old)
	different(t, a, old)
	// the release is as it was given, whatever it is found to be
	different(t, old, equalTo(key("a"), constant(t, 1), ForRelease(old.Release())))
	// neither is the one with a format, whichever way it is asked
	p := parsed(t, "a == 1")
	different(t, a, p)
	different(t, a, subclass(t, p))
	same(t, AndPredicateWithSubpredicates(p), AndPredicateWithSubpredicates(a))
	nested := AndPredicateWithSubpredicates(AndPredicateWithSubpredicates(a, b), a)
	if isEqual, err := nested.IsEqual(parsed(t, "(a == 1 AND a == 1) AND a == 1")); err != nil || isEqual {
		t.Error(isEqual, err)
	}
	if isEqual, err := AndPredicateWithSubpredicates(a, b, a).IsEqual(parsed(t, "a == 1 AND a == 1 AND a == 1")); err != nil || !isEqual {
		t.Error(isEqual, err)
	}
}

// An unmarshalled predicate can't be changed into another once it has parts.
func TestUnmarshalIntoOneWithParts(t *testing.T) {
	p := parsed(t, "a == 1")
	data, _ := p.MarshalJSON()
	built := equalTo(key("a"), constant(t, 1))
	if err := built.UnmarshalJSON(data); err == nil {
		t.Error("a built one took an encoding")
	}
}

func TestWhatCantBeCompiledCanStillBeComparedAndRead(t *testing.T) {
	odd := func() *NSComparisonPredicate { return compare(key("a"), 77, constant(t, 1)) }
	one := odd()
	if one.PredicateOperatorType() != 77 || one.PredicateOperatorType().String() != "NSPredicateOperatorType(77)" {
		t.Error(one.PredicateOperatorType())
	}
	same(t, one, odd())
	_, evaluated := one.EvaluateWithObject(nil)
	_, marshaled := one.MarshalJSON()
	_, moved := one.WithRelease("")
	_, isEqual := one.IsEqual(one)
	for _, err := range []error{evaluated, marshaled, moved, isEqual} {
		if !errors.Is(err, ErrOperatorTypeUnknown) {
			t.Error(err)
		}
	}
	e := testEngine(t)
	results, err := e.EvaluateAll(context.Background(), []*NSPredicate{one.Base(), parsed(t, "a == 1")}, map[string]any{"a": 1}, EvalOptions{})
	if err != nil || results[0].Error == nil || !results[1].Value {
		t.Error(results, err)
	}

	deep := func() Predicate {
		var p Predicate = equalTo(key("a"), constant(t, 1))
		for range 100_000 {
			p = NotPredicateWithSubpredicate(p)
		}
		return p
	}
	x, y := deep(), deep()
	if _, err := x.EvaluateWithObject(nil); !errors.Is(err, ErrNestingTooDeep) {
		t.Error(err)
	}
	same(t, x, y)
	wide := func(v int) Predicate {
		var p Predicate = equalTo(key("a"), constant(t, v))
		for range 60 {
			p = AndPredicateWithSubpredicates(p, p)
		}
		return p
	}
	if _, err := wide(1).EvaluateWithObject(nil); !errors.Is(err, ErrCompiledTooLarge) {
		t.Error(err)
	}
	same(t, wide(1), wide(1))
	different(t, wide(1), wide(2))
}

func TestANilNodeIsAnErrorAndNotAPanic(t *testing.T) {
	one := constant(t, 1)
	var nilPredicate *NSPredicate
	var nilComparison *NSComparisonPredicate
	var nilCompound *NSCompoundPredicate
	var nilExpression *NSExpression
	for name, p := range map[string]Predicate{
		"left":               equalTo(nil, one),
		"right":              equalTo(one, nil),
		"a zero expression":  equalTo(&NSExpression{}, one),
		"a subpredicate":     AndPredicateWithSubpredicates(nil),
		"a nil *NSPredicate": NotPredicateWithSubpredicate(nilPredicate),
		"a nil comparison":   NotPredicateWithSubpredicate(nilComparison),
		"a nil compound":     NotPredicateWithSubpredicate(nilCompound),
		"a zero predicate":   NotPredicateWithSubpredicate(&NSPredicate{}),
		"a zero comparison":  NotPredicateWithSubpredicate(&NSComparisonPredicate{}),
		"deep":               equalTo(ExpressionForFunction("abs:", []*NSExpression{nil}), one),
		"in a list":          equalTo(ExpressionForAggregate([]*NSExpression{nilExpression}), one),
		"a subquery":         equalTo(ExpressionForSubquery(nil, "x", nil), one),
	} {
		_, evaluated := p.EvaluateWithObject(nil)
		_, marshaled := p.Base().MarshalJSON()
		_, moved := p.Base().WithRelease("")
		_, isEqual := p.Base().IsEqual(p)
		for _, err := range []error{evaluated, marshaled, moved, isEqual} {
			if !errors.Is(err, ErrZeroPredicate) {
				t.Error(name, err)
			}
		}
		p.Hash()
		p.Equal(p)
		p.Equal(nil)
		p.Equal(nilComparison)
		_ = p.String()
		p.Base().Release()
		p.Base().Warnings()
		p.Base().CanonicalFormat()
		p.Base().SameTree(nil)
	}
	for _, e := range []*NSExpression{nil, {}} {
		if _, err := e.ExpressionValueWithObject(nil, nil); err == nil {
			t.Error("a nil expression has a value")
		}
		e.Hash()
		e.Equal(e)
		e.ExpressionType()
		e.Arguments()
		e.ConstantValue()
		e.Operand()
		e.Collection()
		e.Predicate()
	}
	for _, p := range []Predicate{nilPredicate, &NSComparisonPredicate{}, &NSCompoundPredicate{}} {
		if _, err := p.EvaluateWithObject(nil); !errors.Is(err, ErrZeroPredicate) {
			t.Error(err)
		}
		p.Hash()
		p.Equal(p)
		_ = p.String()
	}
	nilComparison.LeftExpression()
	nilCompound.Subpredicates()
	(&NSComparisonPredicate{}).Options()
	if _, err := nilPredicate.Subclass(); !errors.Is(err, ErrZeroPredicate) {
		t.Error(err)
	}
}

// Many goroutines read, hash, compare, evaluate and take apart the same nodes, the first time included. It is for go test -race.
func TestOneNodeFromManyGoroutines(t *testing.T) {
	built := AndPredicateWithSubpredicates(equalTo(key("a"), constant(t, 1)), equalTo(key("b"), constant(t, 2)))
	other := AndPredicateWithSubpredicates(built.Subpredicates()...)
	from := parsed(t, "a == 1 AND b == 2")
	var loaded NSPredicate
	data, err := built.MarshalJSON()
	if err != nil {
		t.Fatal(err)
	}
	if err := loaded.UnmarshalJSON(data); err != nil {
		t.Fatal(err)
	}
	fresh := AndPredicateWithSubpredicates(built.Subpredicates()...)
	object := map[string]any{"a": 1, "b": 2}
	var done sync.WaitGroup
	var parts [32]Predicate
	for i := range len(parts) {
		done.Go(func() {
			s, err := from.Subclass()
			if err != nil {
				t.Error(err)
				return
			}
			parts[i] = s
			for _, p := range []Predicate{fresh, built, other, &loaded, from, s} {
				if ok, err := p.EvaluateWithObject(object); !ok || err != nil {
					t.Error(ok, err)
				}
				p.Hash()
				p.Equal(fresh)
				_ = p.String()
			}
			if !fresh.Equal(other) || !loaded.Equal(fresh) || fresh.Hash() != built.Hash() || loaded.Hash() != built.Hash() {
				t.Error("not equal")
			}
		})
	}
	done.Wait()
	if slices.ContainsFunc(parts[:], func(p Predicate) bool { return p != parts[0] }) {
		t.Error("one predicate was taken apart twice")
	}
}

func TestExpressions(t *testing.T) {
	e, err := ExpressionWithFormat("%K + %@", KeyPath("a.b"), 1)
	if err != nil {
		t.Fatal(err)
	}
	sameExpression(t, e, ExpressionForFunction("add:to:", []*NSExpression{key("a.b"), constant(t, 1)}))
	if !answers(t, equalTo(e, constant(t, 3)), map[string]any{"a": map[string]any{"b": 2}}) {
		t.Error("in a predicate")
	}
	object := map[string]any{"a": map[string]any{"b": 2}, "l": []any{1, 2, 3}}
	for format, want := range map[string]any{
		"a.b + 1": int64(3), "a": map[string]any{"b": int64(2)}, "missing": nil, "4 / 2.0": 2.0, "YES": true,
		"9223372036854775807": int64(math.MaxInt64), "SUBQUERY(l, $x, $x > $least)": []any{int64(2), int64(3)},
		"{a.b, 'x', $least}": []any{int64(2), "x", int64(1)},
	} {
		x, err := ExpressionWithFormat(format)
		if err != nil {
			t.Fatal(err)
		}
		got, err := x.ExpressionValueWithObject(object, map[string]any{"least": 1})
		if err != nil || !reflect.DeepEqual(got, want) {
			t.Errorf("%s: %#v, %v", format, got, err)
		}
	}
	engine := testEngine(t)
	ctx := context.Background()
	now := time.Date(2026, 12, 20, 0, 0, 0, 0, time.UTC)
	x, err := engine.ExpressionWithFormat(ctx, "now()", nil)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := engine.ExpressionValueWithObject(ctx, x, nil, EvalOptions{Now: now}); err != nil || got != now {
		t.Error(got, err)
	}
	old, err := engine.ExpressionWithFormat(ctx, "CAST(1, 'NSString')", nil, ForRelease("10.4"))
	if err != nil {
		t.Fatal(err)
	}
	if got, err := engine.ExpressionValueWithObject(ctx, old, nil, EvalOptions{}, ForRelease("10.4")); err != nil || got != "1" {
		t.Error(got, err)
	}
	var perr *Error
	for format, want := range map[string]struct {
		code     Code
		position int
	}{"": {CodeExpectedValue, 0}, "'😀' +": {CodeExpectedValue, 5}, "a == 1": {CodeNotAnExpression, -1}} {
		_, err := ExpressionWithFormat(format)
		if !errors.As(err, &perr) || perr.Code != string(want.code) || (want.position >= 0) != (perr.Position != nil) || perr.Position != nil && *perr.Position != want.position {
			t.Error(format, err)
		}
	}
	if _, err := ExpressionForVariable("v").ExpressionValueWithObject(nil, nil); !errors.Is(err, ErrVariableNotBound) {
		t.Error(err)
	}
	if _, err := key("a\xff").ExpressionValueWithObject(nil, nil); err == nil {
		t.Error("a key path that isn't UTF-8")
	}
}

func TestAKeyPathOfAnyKindIsOnlyKeys(t *testing.T) {
	for _, c := range []struct {
		path   string
		object map[string]any
	}{{"b c", map[string]any{"b c": 1}}, {"", map[string]any{"": 1}}, {"a.", map[string]any{"a": map[string]any{"": 1}}}, {"and", map[string]any{"and": 1}}, {"self", map[string]any{"self": 1}}, {"SELF", map[string]any{"SELF": 1}}, {"l[0]", map[string]any{"l[0]": 1}}} {
		p := equalTo(key(c.path), constant(t, 1))
		if !answers(t, p, c.object) {
			t.Error(c.path)
		}
		format, args := p.CanonicalFormat()
		e := testEngine(t)
		again, err := e.PredicateFromCanonical(context.Background(), format, args)
		if err != nil {
			t.Fatal(err)
		}
		if !again.SameTree(p) || subclass(t, again).(*NSComparisonPredicate).LeftExpression().KeyPath() != c.path {
			t.Error(c.path, format)
		}
	}
}

func TestFillingInVariables(t *testing.T) {
	p := equalTo(ExpressionForFunction("from:subtract:", []*NSExpression{constant(t, 0), ExpressionForVariable("v")}), key("a"))
	filled, err := p.PredicateWithSubstitutionVariables(map[string]any{"v": 5})
	if err != nil {
		t.Fatal(err)
	}
	q := subclass(t, filled).(*NSComparisonPredicate)
	sameExpression(t, q.LeftExpression().Arguments()[1], constant(t, 5))
	if !answers(t, q, map[string]any{"a": -5}) {
		t.Error("answer")
	}
	from, err := parsed(t, "-$v == a").PredicateWithSubstitutionVariables(map[string]any{"v": 5})
	if err != nil {
		t.Fatal(err)
	}
	sameExpression(t, subclass(t, from).(*NSComparisonPredicate).LeftExpression(), q.LeftExpression())
}

func TestEnumNames(t *testing.T) {
	for _, c := range []struct {
		value fmt.Stringer
		want  string
	}{
		{NSBetweenPredicateOperatorType, "NSBetweenPredicateOperatorType"},
		{NSAnyPredicateModifier, "NSAnyPredicateModifier"},
		{NSNotPredicateType, "NSNotPredicateType"},
		{NSConditionalExpressionType, "NSConditionalExpressionType"},
		{NSComparisonPredicateOptions(0), "NSComparisonPredicateOptions(0)"},
		{NSCaseInsensitivePredicateOption | NSNormalizedPredicateOption, "NSCaseInsensitivePredicateOption|NSNormalizedPredicateOption"},
		{NSDiacriticInsensitivePredicateOption | 8, "NSDiacriticInsensitivePredicateOption|8"},
	} {
		if got := c.value.String(); got != c.want {
			t.Error(got, c.want)
		}
	}
}

func BenchmarkFirstReadOfAView(b *testing.B) {
	e, err := NewEngine(context.Background())
	if err != nil {
		b.Fatal(err)
	}
	defer e.Close(context.Background())
	p, err := e.PredicateWithFormat(context.Background(), "age >= 18 AND name BEGINSWITH[c] 'a'", nil)
	if err != nil {
		b.Fatal(err)
	}
	data, _ := p.MarshalBinary()
	for b.Loop() {
		var q NSPredicate
		if err := q.UnmarshalBinary(data); err != nil {
			b.Fatal(err)
		}
		if _, err := q.Subclass(); err != nil {
			b.Fatal(err)
		}
	}
}

func isLibraryError(err error, code Code) bool {
	var perr *Error
	return errors.As(err, &perr) && perr.Code == string(code) && !strings.Contains(err.Error(), "unreadable response")
}

func TestADateThatCantBeReadIsTheLibrarysError(t *testing.T) {
	const date = `{"date":"55871-11-09T22:13:20Z"}`
	_, err := readView([]byte(`{"nodes":[{"constant_value":{"constant_value":`+date+`}}],"root":0}`), "")
	if !isLibraryError(err, CodeViewInvalid) || !strings.Contains(err.Error(), "date") {
		t.Error("a view:", err)
	}
	for _, value := range []string{date, `{"date":"-1149-02-15T14:13:20Z"}`, `[` + date + `]`} {
		if _, err := readValue([]byte(value)); !isLibraryError(err, CodeRequestInvalid) || !strings.Contains(err.Error(), "date") {
			t.Error("a value:", value, err)
		}
	}
	// What the core makes of these can change, but an error is always the library's own.
	check := func(err error) {
		var perr *Error
		if err != nil && (!errors.As(err, &perr) || strings.Contains(err.Error(), "unreadable response")) {
			t.Error(err)
		}
	}
	p := parsed(t, "d < CAST(1700000000000,'NSDate')")
	_, err = p.Subclass()
	check(err)
	_, err = AndPredicateWithSubpredicates(p).EvaluateWithObject(map[string]any{"d": time.Unix(0, 0)})
	check(err)
	e, err := ExpressionWithFormat("d - 1e11")
	if err != nil {
		t.Fatal(err)
	}
	_, err = e.ExpressionValueWithObject(map[string]any{"d": time.Date(2020, 1, 1, 0, 0, 0, 0, time.UTC)}, nil)
	check(err)
}

func TestLoadingAPredicateAsItsClass(t *testing.T) {
	comparison := equalTo(key("a"), constant(t, 1))
	compound := AndPredicateWithSubpredicates(comparison, comparison)
	type rule struct {
		When *NSComparisonPredicate
		All  *NSCompoundPredicate
		None *NSComparisonPredicate
	}
	data, err := json.Marshal(rule{When: comparison, All: compound})
	if err != nil {
		t.Fatal(err)
	}
	var got rule
	if err := json.Unmarshal(data, &got); err != nil {
		t.Fatal(err)
	}
	if got.None != nil || !got.When.Equal(comparison) || !got.All.Equal(compound) || got.When.LeftExpression().KeyPath() != "a" || len(got.All.Subpredicates()) != 2 {
		t.Error(got)
	}
	and, err := compound.MarshalBinary()
	if err != nil {
		t.Fatal(err)
	}
	one, err := comparison.MarshalBinary()
	if err != nil {
		t.Fatal(err)
	}
	for name, err := range map[string]error{
		"comparison from a compound":     new(NSComparisonPredicate).UnmarshalBinary(and),
		"compound from a comparison":     new(NSCompoundPredicate).UnmarshalJSON(one),
		"a compound into a struct field": json.Unmarshal([]byte(`{"When":`+string(and)+`}`), new(rule)),
	} {
		if err == nil || !strings.Contains(err.Error(), "compound") && !strings.Contains(err.Error(), "comparison") {
			t.Error(name, err)
		}
	}
	// Loading over one that is there leaves the predicate that was there alone, and one with parts isn't loaded over.
	before := parsed(t, "a == 1 OR b == 2")
	held := &NSCompoundPredicate{before}
	if err := held.UnmarshalBinary(and); err != nil || held.NSPredicate == before {
		t.Error(err)
	}
	if err := got.When.UnmarshalBinary(one); err == nil {
		t.Error("one that was taken apart took an encoding")
	}
	var nilComparison *NSComparisonPredicate
	if err := nilComparison.UnmarshalBinary(one); !errors.Is(err, ErrZeroPredicate) {
		t.Error(err)
	}
	// One that claims to be of the other kind is found out when it is checked.
	claims := strings.Replace(string(and), `"kind":"compound"`, `"kind":"comparison"`, 1)
	var wrong NSComparisonPredicate
	if err := wrong.UnmarshalBinary([]byte(claims)); err != nil {
		t.Fatal(err)
	}
	if _, err := wrong.EvaluateWithObject(nil); !isLibraryError(err, CodeCompiledInvalid) && !isLibraryError(err, CodeCompiledSourceMismatch) {
		t.Error(err)
	}
}

func TestAClassMadeByHandReadsItsParts(t *testing.T) {
	c := &NSComparisonPredicate{parsed(t, "a == 1")}
	if c.LeftExpression().KeyPath() != "a" || c.PredicateOperatorType() != NSEqualToPredicateOperatorType {
		t.Error(c.LeftExpression(), c.PredicateOperatorType())
	}
	all := &NSCompoundPredicate{parsed(t, "a == 1 AND b == 2")}
	if len(all.Subpredicates()) != 2 || all.CompoundPredicateType() != NSAndPredicateType {
		t.Error(all.Subpredicates())
	}
}

func TestEveryMethodOfAPredicateIsSafeOnANilClass(t *testing.T) {
	base := reflect.TypeFor[*NSPredicate]()
	for _, class := range []reflect.Type{reflect.TypeFor[*NSComparisonPredicate](), reflect.TypeFor[*NSCompoundPredicate]()} {
		for i := range base.NumMethod() {
			name := base.Method(i).Name
			method, ok := class.MethodByName(name)
			if !ok {
				t.Error(class, "has no", name)
				continue
			}
			call := func(receiver reflect.Type, f reflect.Value) (out []string, panicked any) {
				defer func() { panicked = recover() }()
				args := []reflect.Value{reflect.Zero(receiver)}
				n := f.Type().NumIn()
				if f.Type().IsVariadic() {
					n--
				}
				for j := 1; j < n; j++ {
					args = append(args, reflect.Zero(f.Type().In(j)))
				}
				for _, result := range f.Call(args) {
					out = append(out, fmt.Sprint(result.Interface()))
				}
				return out, nil
			}
			want, _ := call(base, base.Method(i).Func)
			got, panicked := call(class, method.Func)
			if panicked != nil || !slices.Equal(got, want) {
				t.Error(class, name, got, want, panicked)
			}
		}
	}
}

func TestPrintingAndMarshalingAnExpression(t *testing.T) {
	e := key("a")
	const view = `{"nodes":[{"key_path":{"key_path":"a"}}],"root":0}`
	if e.String() != "a" || fmt.Sprint(e) != "a" || fmt.Sprintf("%v", []*NSExpression{e}) != "[a]" {
		t.Error(e)
	}
	data, err := json.Marshal(e)
	if err != nil || string(data) != view {
		t.Error(string(data), err)
	}
	var none *NSExpression
	if none.String() != "<no expression>" {
		t.Error(none.String())
	}
	if _, err := none.MarshalJSON(); !errors.Is(err, ErrZeroPredicate) {
		t.Error(err)
	}
	if data, err := json.Marshal(none); err != nil || string(data) != "null" {
		t.Error(string(data), err)
	}
	if _, err := json.Marshal(&NSExpression{}); !errors.Is(err, ErrZeroPredicate) {
		t.Error(err)
	}
	broken := ExpressionForAggregate([]*NSExpression{nil})
	if _, err := json.Marshal(broken); err == nil {
		t.Error("marshaled an expression with a nil part")
	}
	if !strings.HasPrefix(broken.String(), "<no expression: ") {
		t.Error(broken.String())
	}
}

// Composing predicates of an engine of one's own makes no shared engine. It runs in a process of its own, where no other test has made one.
func TestComposingStartsNoSharedEngine(t *testing.T) {
	if os.Getenv("MOOF_ALONE") == "" {
		cmd := exec.Command(os.Args[0], "-test.run=^TestComposingStartsNoSharedEngine$", "-test.v")
		cmd.Env = append(os.Environ(), "MOOF_ALONE=1")
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatal(err, string(out))
		}
		return
	}
	ctx := context.Background()
	e, err := NewEngine(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer e.Close(ctx)
	p, err := e.PredicateWithFormat(ctx, "a == 1 AND b == 2", nil)
	if err != nil {
		t.Fatal(err)
	}
	all := AndPredicateWithSubpredicates(p, NotPredicateWithSubpredicate(p))
	sub := ExpressionForSubquery(ExpressionForKeyPath("c"), "x", p)
	r, err := e.EvaluateDetailed(ctx, all.NSPredicate, map[string]any{"a": 1, "b": 2}, EvalOptions{})
	if err != nil || r.Error != nil || r.Value {
		t.Fatal(r, err)
	}
	if _, err := e.ExpressionValueWithObject(ctx, sub, map[string]any{"c": []any{}}, EvalOptions{}); err != nil {
		t.Fatal(err)
	}
	if _, err := e.Subclass(ctx, all.NSPredicate); err != nil {
		t.Fatal(err)
	}
	if shared.engine.Load() != nil {
		t.Error("the shared engine was made")
	}
	if _, ok := all.Subpredicates()[0].(*NSCompoundPredicate); !ok {
		t.Error("a part isn't of its class", all.Subpredicates())
	}
}

func TestABetweenHasNoOptions(t *testing.T) {
	bounds, err := ExpressionForConstantValue([]any{1, 2})
	if err != nil {
		t.Fatal(err)
	}
	between := PredicateWithLeftExpression(ExpressionForKeyPath("a"), bounds, NSDirectPredicateModifier, NSBetweenPredicateOperatorType, 5)
	if between.Options() != 0 {
		t.Errorf("options: %d", between.Options())
	}
	data, err := between.MarshalBinary()
	if err != nil {
		t.Fatal(err)
	}
	var loaded NSPredicate
	if err := loaded.UnmarshalBinary(data); err != nil || !loaded.Equal(between) {
		t.Errorf("it isn't equal to itself once stored: %v", err)
	}
	if ok, err := between.EvaluateWithObject(map[string]any{"a": 2}); !ok || err != nil {
		t.Errorf("%v %v", ok, err)
	}
}
