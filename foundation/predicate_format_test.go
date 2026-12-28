package foundation

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"testing"
)

func formatted(t *testing.T, format string, args ...any) *NSPredicate {
	t.Helper()
	p, err := PredicateWithFormat(format, args...)
	if err != nil {
		t.Fatal(err)
	}
	return p.Base()
}

func warningCodes(warnings []Warning) []string {
	var codes []string
	for _, w := range warnings {
		codes = append(codes, string(w.Code))
	}
	return codes
}

func TestPredicateFormat(t *testing.T) {
	for _, c := range []struct {
		format string
		args   []any
		want   string
	}{
		{"a == %@", []any{"q\"uo'te\\ \U0001f600"}, "a == \"q\\\"uo'te\\\\ \U0001f600\""},
		{"%K == 1 AND %K.%K == 2", []any{KeyPath("in"), KeyPath("a"), KeyPath("not")}, "#in == 1 AND a.#not == 2"},
		// half of a surrogate pair, which is left out of a format
		{`a == "x\ud83d"`, nil, `a == "x"`},
	} {
		p := formatted(t, c.format, c.args...)
		if got := p.PredicateFormat(); got != c.want || p.PredicateFormatWarnings() != nil {
			t.Errorf("%s: %q, %v, want %q", c.format, got, p.PredicateFormatWarnings(), c.want)
		}
	}
	// an argument that isn't UTF-8 is refused before there is a predicate
	if _, err := PredicateWithFormat("a == %@", "\xed\xa0\xbd"); err == nil {
		t.Error("half a surrogate pair was taken")
	}
	var none *NSPredicate
	var zero NSPredicate
	if none.PredicateFormat() != "" || zero.PredicateFormat() != "" || zero.PredicateFormatWarnings() != nil {
		t.Error("a predicate that was never made has a text")
	}
}

func TestPredicateFormatOfAnOlderRelease(t *testing.T) {
	e := testEngine(t)
	p, err := e.PredicateWithFormat(t.Context(), "sum:({1, 2}) == 3", nil, ForRelease("10.5.8"))
	if err != nil {
		t.Fatal(err)
	}
	if got := p.Base().PredicateFormat(); got != "sum:(\n    {1, 2}\n) == 3" {
		t.Errorf("%q", got)
	}
	subclass, err := p.Base().Subclass()
	if err != nil {
		t.Fatal(err)
	}
	if got := subclass.(*NSComparisonPredicate).LeftExpression().String(); got != "sum:(\n    {1, 2}\n)" {
		t.Errorf("%q", got)
	}
}

func TestPredicateFormatOfAKeyPathByItsSelector(t *testing.T) {
	item, same := formatted(t, "a.b[0] == 1"), formatted(t, "a.'b' == 1")
	read := ExpressionForFunctionSelectorName(ExpressionForKeyPath("a"), "valueForKeyPath:", []*NSExpression{constant(t, "b")})
	called := PredicateWithLeftExpression(read, constant(t, 1), NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0)
	both := AndPredicateWithSubpredicates(item, called, same)
	stored, err := json.Marshal(both)
	if err != nil {
		t.Fatal(err)
	}
	var again NSPredicate
	if err := json.Unmarshal(stored, &again); err != nil {
		t.Fatal(err)
	}
	const want = `a.b[0] == 1 AND FUNCTION(a, "valueForKeyPath:" , "b") == 1 AND a."b" == 1`
	for _, p := range []*NSPredicate{both.Base(), &again} {
		if got := p.PredicateFormat(); got != want || p.PredicateFormatWarnings() != nil {
			t.Error(got, p.PredicateFormatWarnings())
		}
	}
	if got := item.PredicateFormat(); got != "a.b[0] == 1" || item.PredicateFormatWarnings() != nil {
		t.Error(got, item.PredicateFormatWarnings())
	}
	// NSPredicate finds the two equal
	subclass, err := same.Subclass()
	if err != nil {
		t.Fatal(err)
	}
	parsed := subclass.(*NSComparisonPredicate).LeftExpression()
	if equal, err := called.IsEqual(same); err != nil || !equal || !read.Equal(parsed) || read.Hash() != parsed.Hash() {
		t.Error("the two aren't equal", err)
	}
	if read.ClassName() != "NSFunctionExpression" || parsed.ClassName() != "" {
		t.Error(read.ClassName(), parsed.ClassName())
	}
}

func TestPredicateFormatWarningsOnTheParts(t *testing.T) {
	p := formatted(t, "a == %@ AND b == 1", nil)
	if got := p.PredicateFormat(); got != "a == nil AND b == 1" || !slices.Equal(warningCodes(p.PredicateFormatWarnings()), []string{"text-differs"}) {
		t.Fatal(got, p.PredicateFormatWarnings())
	}
	subclass, err := p.Subclass()
	if err != nil {
		t.Fatal(err)
	}
	// the view doesn't say which part it is about, so each has it
	for _, part := range subclass.(*NSCompoundPredicate).Subpredicates() {
		if !slices.Equal(warningCodes(part.Base().PredicateFormatWarnings()), []string{"text-differs"}) {
			t.Error(part.Base().PredicateFormat(), part.Base().PredicateFormatWarnings())
		}
	}
	if got := subclass.(*NSCompoundPredicate).Subpredicates()[0].Base().PredicateFormat(); got != "a == nil" {
		t.Error(got)
	}
}

func TestPredicateFormatOfBuiltOnes(t *testing.T) {
	x, err := ExpressionForConstantValue("x")
	if err != nil {
		t.Fatal(err)
	}
	a := ExpressionForKeyPath("a")
	built := PredicateWithLeftExpression(a, x, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0)
	if got := built.PredicateFormat(); got != `a == "x"` {
		t.Error(got)
	}
	if got := AndPredicateWithSubpredicates(built, built).PredicateFormat(); got != `a == "x" AND a == "x"` {
		t.Error(got)
	}
	substituted, err := formatted(t, "a == $v").PredicateWithSubstitutionVariables(map[string]any{"v": []any{1, "x"}})
	if err != nil {
		t.Fatal(err)
	}
	if got := substituted.PredicateFormat(); got != `a == {1, "x"}` {
		t.Error(got)
	}
	if got := ExpressionForFunction("add:to:", []*NSExpression{a, x}).String(); got != `a + "x"` {
		t.Error(got)
	}
	if got := x.String(); got != `"x"` {
		t.Error(got)
	}
	// one that can't be compiled still has a text
	named := PredicateWithLeftExpression(ExpressionForVariable("é b"), x, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0)
	if _, err := named.EvaluateWithObject(nil); err == nil {
		t.Error("a variable that isn't a word was evaluated")
	}
	if got := named.PredicateFormat(); got != `$é b == "x"` || named.PredicateFormatWarnings() != nil {
		t.Error(got, named.PredicateFormatWarnings())
	}
}

func TestPredicateFormatFromManyGoroutines(t *testing.T) {
	p := formatted(t, "a == 1 AND b IN {'x', 'y'}")
	var wg sync.WaitGroup
	for range 8 {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for range 50 {
				if got := p.PredicateFormat(); got != `a == 1 AND b IN {"x", "y"}` {
					t.Error(got)
					return
				}
				subclass, err := p.Subclass()
				if err != nil {
					t.Error(err)
					return
				}
				if got := subclass.(*NSCompoundPredicate).Subpredicates()[1].(*NSComparisonPredicate).RightExpression().String(); got != `{"x", "y"}` {
					t.Error(got)
					return
				}
			}
		}()
	}
	wg.Wait()
}

// A compiled predicate of a line, or what its view is of, prints what the line has.
func TestFixtureFormats(t *testing.T) {
	count := 0
	for _, name := range []string{"compiled.ndjson", "view.ndjson"} {
		f, err := os.Open(filepath.Join("..", "spec", "foundation", "nspredicate", "fixtures", name))
		if err != nil {
			t.Fatal(err)
		}
		defer f.Close()
		r := bufio.NewReaderSize(f, 1<<20)
		for {
			text, err := r.ReadBytes('\n')
			if len(text) > 1 {
				if checkFixtureFormat(t, text) {
					count++
				}
			}
			if err == io.EOF {
				break
			}
			if err != nil {
				t.Fatal(err)
			}
		}
	}
	if count <= 3000 {
		t.Errorf("only %d texts", count)
	}
}

func checkFixtureFormat(t *testing.T, text []byte) bool {
	var line struct {
		ID, Request, Response string
		Format                *string
		FormatWarnings        []string `json:"format_warnings"`
	}
	if err := json.Unmarshal(text, &line); err != nil {
		t.Fatal(err)
	}
	if line.Format == nil {
		return false
	}
	type about struct {
		Compiled json.RawMessage
		View     json.RawMessage
		Release  string
	}
	var named struct{ Request string }
	var request, response about
	if err := json.Unmarshal([]byte(line.Request), &named); err != nil {
		t.Fatal(line.ID, err)
	}
	// a request whose release or compiled predicate is of another type is one that a line has no text for
	_ = json.Unmarshal([]byte(named.Request), &request)
	if err := json.Unmarshal([]byte(line.Response), &response); err != nil {
		t.Fatal(line.ID, err)
	}
	var compiled string
	if json.Unmarshal(response.Compiled, &compiled) != nil {
		_ = json.Unmarshal(request.Compiled, &compiled)
	}
	var got string
	// an expression has no warnings to ask for
	warnings := line.FormatWarnings
	if compiled != "" {
		p := new(NSPredicate)
		if err := p.UnmarshalJSON([]byte(compiled)); err != nil {
			t.Fatal(line.ID, err)
		}
		got, warnings = p.PredicateFormat(), warningCodes(p.PredicateFormatWarnings())
	} else {
		view, release := response.View, response.Release
		if view == nil {
			view, release = request.View, request.Release
		}
		root, err := readView(view, release)
		if err != nil {
			t.Fatal(line.ID, err)
		}
		switch node := root.(type) {
		case Predicate:
			got, warnings = node.Base().PredicateFormat(), warningCodes(node.Base().PredicateFormatWarnings())
		case *NSExpression:
			got = node.String()
		}
	}
	if got != *line.Format || !slices.Equal(warnings, line.FormatWarnings) {
		t.Fatalf("%s: %q %v, want %q %v", line.ID, got, warnings, *line.Format, line.FormatWarnings)
	}
	return true
}

func TestPredicateFormatWarningsOfAPredicateMadeFromOthers(t *testing.T) {
	warned, other := formatted(t, "a == %@", nil), formatted(t, "b == 1")
	both := AndPredicateWithSubpredicates(warned, other)
	sides := comparisonOf(t, warned)
	nilFormat, err := ExpressionWithFormat("%@", nil)
	if err != nil {
		t.Fatal(err)
	}
	one, err := ExpressionForConstantValue(1)
	if err != nil {
		t.Fatal(err)
	}
	equal := func(left, right *NSExpression) Predicate {
		return PredicateWithLeftExpression(left, right, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0)
	}
	part := compoundOf(t, formatted(t, "a == %@ AND b == 1", nil)).Subpredicates()[0]
	older, err := both.WithRelease("14.0")
	if err != nil {
		t.Fatal(err)
	}
	olderPart, err := both.Subpredicates()[0].Base().WithRelease("14.0")
	if err != nil {
		t.Fatal(err)
	}
	olderPartOfWarned, err := part.Base().WithRelease("14.0")
	if err != nil {
		t.Fatal(err)
	}
	filled, err := AndPredicateWithSubpredicates(warned, formatted(t, "c == $v")).PredicateWithSubstitutionVariables(map[string]any{"v": 1})
	if err != nil {
		t.Fatal(err)
	}
	for name, p := range map[string]Predicate{
		"and":                                both,
		"not of one":                         NotPredicateWithSubpredicate(warned),
		"or of an and":                       OrPredicateWithSubpredicates(other, both),
		"of its sides":                       equal(sides.LeftExpression(), sides.RightExpression()),
		"of a part":                          NotPredicateWithSubpredicate(part),
		"in a function":                      equal(ExpressionForFunction("count:", []*NSExpression{ExpressionForAggregate([]*NSExpression{sides.RightExpression()})}), one),
		"in a subquery":                      equal(ExpressionForSubquery(ExpressionForKeyPath("l"), "x", warned), one),
		"from an expression's format":        equal(ExpressionForKeyPath("a"), nilFormat),
		"with another release":               older,
		"a part with another release":        olderPart,
		"a parsed part with another release": olderPartOfWarned,
		"with variables":                     filled,
		"a part of one with variables":       compoundOf(t, filled).Subpredicates()[0],
	} {
		if got := warningCodes(p.PredicateFormatWarnings()); !slices.Equal(got, []string{"text-differs"}) {
			t.Errorf("%s: %v", name, got)
		}
	}
	if got := AndPredicateWithSubpredicates(other, other).PredicateFormatWarnings(); got != nil {
		t.Error(got)
	}
}

func TestAHandedOutExpressionHasThePredicatesRelease(t *testing.T) {
	e := testEngine(t)
	data := []byte("\x01\x02")
	old, err := e.PredicateWithFormat(t.Context(), "a == %@", []any{data}, ForRelease("10.14.6"))
	if err != nil {
		t.Fatal(err)
	}
	sides := comparisonOf(t, old.Base())
	equal := func(right *NSExpression, opts ...CompileOption) *NSComparisonPredicate {
		return PredicateWithLeftExpression(ExpressionForKeyPath("a"), right, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0, opts...)
	}
	newer := equal(sides.RightExpression(), ForRelease("27.3"))
	for _, p := range []*NSComparisonPredicate{newer, equal(sides.RightExpression())} {
		if got := p.RightExpression().String(); got != "{length = 2, bytes = 0x0102}" || !p.RightExpression().Equal(sides.RightExpression()) {
			t.Error(got)
		}
	}
	constant, err := ExpressionForConstantValue(data)
	if err != nil {
		t.Fatal(err)
	}
	if got := equal(constant, ForRelease("10.14.6")).RightExpression().String(); got != "<0102>" {
		t.Error(got)
	}
	nested := equal(ExpressionForFunction("abs:", []*NSExpression{constant}), ForRelease("10.14.6"))
	if got := nested.RightExpression().Arguments()[0].String(); got != "<0102>" {
		t.Error(got)
	}
	inNewer := equal(ExpressionForFunction("abs:", []*NSExpression{sides.RightExpression()}))
	if got := inNewer.RightExpression().Arguments()[0].String(); got != "{length = 2, bytes = 0x0102}" {
		t.Error(got)
	}
}

func comparisonOf(t *testing.T, p *NSPredicate) *NSComparisonPredicate {
	t.Helper()
	class, err := p.Subclass()
	if err != nil {
		t.Fatal(err)
	}
	return class.(*NSComparisonPredicate)
}

func compoundOf(t *testing.T, p *NSPredicate) *NSCompoundPredicate {
	t.Helper()
	class, err := p.Subclass()
	if err != nil {
		t.Fatal(err)
	}
	return class.(*NSCompoundPredicate)
}

func TestEnginePredicateFormat(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	text, warnings, err := e.PredicateFormat(ctx, mustCompile(t, e, "size == %@", nil))
	if text != "SIZE == nil" || !slices.Equal(warningCodes(warnings), []string{"text-differs"}) || err != nil {
		t.Error(text, warnings, err)
	}
	text, warnings, err = e.PredicateFormat(ctx, equalTo(key("a"), constant(t, 1)).Base())
	if text != "a == 1" || warnings != nil || err != nil {
		t.Error(text, warnings, err)
	}
	var refused *Error
	if _, _, err = e.PredicateFormat(ctx, compare(key("a"), 77, constant(t, 1)).Base()); !errors.As(err, &refused) || refused.Code != CodeOperatorTypeUnknown {
		t.Error(err)
	}
	var zero NSPredicate
	if _, _, err = e.PredicateFormat(ctx, &zero); !errors.Is(err, ErrZeroPredicate) {
		t.Error(err)
	}
	canceled, cancel := context.WithCancel(ctx)
	cancel()
	if _, _, err = e.PredicateFormat(canceled, mustCompile(t, e, "a == 1")); !errors.Is(err, context.Canceled) {
		t.Error(err)
	}
}

func TestParseWarnings(t *testing.T) {
	ctx := context.Background()
	e := testEngine(t)
	for format, want := range map[string][]string{"size == 10": {"bare-word"}, "a == 1": nil, "a ==": nil} {
		got, err := e.ParsePredicate(ctx, format, PredicateOptions{})
		if err != nil || !slices.Equal(warningCodes(got.Warnings), want) {
			t.Error(format, got.Warnings, err)
		}
	}
}

// A part that can't be asked about its text is an error, since its warnings would be missing.
func TestDifferencesOfAPartThatCantBeAsked(t *testing.T) {
	built := AndPredicateWithSubpredicates(formatted(t, "a == %@", nil))
	if _, err := built.Base().differences(context.Background(), closedEngine(t)); !errors.Is(err, ErrEngineClosed) {
		t.Error(err)
	}
}

func TestPredicateFormatWarningsOfAnExpression(t *testing.T) {
	expression := func(format string, args ...any) *NSExpression {
		e, err := ExpressionWithFormat(format, args...)
		if err != nil {
			t.Fatal(err)
		}
		return e
	}
	check := func(e *NSExpression, want ...string) {
		t.Helper()
		if got := warningCodes(e.PredicateFormatWarnings()); !slices.Equal(got, want) {
			t.Errorf("%s: %v, want %v", e, got, want)
		}
	}
	check(expression("%@", nil), "text-differs")
	check(expression("a.b + 1"))
	check(constant(t, map[string]any{"a": 1, "b": 2}), "text-unconfirmed")
	subclass, err := formatted(t, "a == %@", nil).Subclass()
	if err != nil {
		t.Fatal(err)
	}
	part := subclass.(*NSComparisonPredicate).RightExpression()
	check(part, "text-differs")
	check(ExpressionForAggregate([]*NSExpression{part}), "text-differs")
	check(ExpressionForSubquery(key("a"), "x", formatted(t, "$x == %@", nil)), "text-differs")
	var none *NSExpression
	check(none)
}
