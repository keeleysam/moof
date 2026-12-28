package foundation_test

import (
	"context"
	"errors"
	"fmt"
	"log"
	"time"

	"github.com/keeleysam/moof/foundation"
)

// Make a predicate once, keep it, and evaluate it for as many objects as there are, from any goroutine.
func Example() {
	adults, err := foundation.PredicateWithFormat("%K >= %@ AND name BEGINSWITH[c] $prefix", foundation.KeyPath("age"), 18)
	if err != nil {
		log.Fatal(err)
	}

	people := []map[string]any{{"name": "Ana", "age": 34}, {"name": "amir", "age": 12}, {"name": "Ben", "age": 51}}
	for _, person := range people {
		ok, err := adults.EvaluateWithObject(person, map[string]any{"prefix": "a"})
		if err != nil {
			log.Fatal(err)
		}
		fmt.Println(person["name"], ok)
	}
	// Output:
	// Ana true
	// amir false
	// Ben false
}

// An Engine has the same names with a context, which can have a deadline, and options, such as the macOS release to behave as.
func ExampleEngine() {
	ctx, cancel := context.WithTimeout(context.Background(), time.Minute)
	defer cancel()
	engine, err := foundation.SharedEngine()
	if err != nil {
		log.Fatal(err)
	}

	p, err := engine.PredicateWithFormat(ctx, "name ==[c] %@", []any{"ana"}, foundation.ForRelease("14.8.7"))
	if err != nil {
		log.Fatal(err)
	}
	ok, err := engine.EvaluateWithObject(ctx, p, map[string]any{"name": "Ana"}, foundation.EvalOptions{})
	fmt.Println(ok, err, p.Release())

	_, err = engine.PredicateWithFormat(ctx, "name ==[c] %@", []any{"ana"}, foundation.ForRelease("10.4.11"))
	fmt.Println(errors.Is(err, foundation.ErrReleaseDoesntParse))
	// Output:
	// true <nil> 14.8.7-23J520
	// true
}

// The same predicate from a format and from parts, and a look at what one is made of.
func ExampleNSPredicate_Subclass() {
	parsed, err := foundation.PredicateWithFormat("age >= 18 AND name BEGINSWITH[c] 'a'")
	if err != nil {
		log.Fatal(err)
	}

	age, err := foundation.ExpressionForConstantValue(18)
	if err != nil {
		log.Fatal(err)
	}
	a, err := foundation.ExpressionForConstantValue("a")
	if err != nil {
		log.Fatal(err)
	}
	built := foundation.AndPredicateWithSubpredicates(
		foundation.PredicateWithLeftExpression(foundation.ExpressionForKeyPath("age"), age, foundation.NSDirectPredicateModifier, foundation.NSGreaterThanOrEqualToPredicateOperatorType, 0),
		foundation.PredicateWithLeftExpression(foundation.ExpressionForKeyPath("name"), a, foundation.NSDirectPredicateModifier, foundation.NSBeginsWithPredicateOperatorType, foundation.NSCaseInsensitivePredicateOption),
	)
	fmt.Println(built)
	fmt.Println(built.EvaluateWithObject(map[string]any{"age": 34, "name": "Ana"}))
	fmt.Println(built.IsEqual(parsed))

	whole, err := parsed.Subclass()
	if err != nil {
		log.Fatal(err)
	}
	if compound, ok := whole.(*foundation.NSCompoundPredicate); ok {
		for _, sub := range compound.Subpredicates() {
			if c, ok := sub.(*foundation.NSComparisonPredicate); ok {
				fmt.Println(c.LeftExpression().KeyPath(), c.PredicateOperatorType(), c.RightExpression().ConstantValue())
			}
		}
	}
	// Output:
	// age >= 18 AND name BEGINSWITH[c] "a"
	// true <nil>
	// true <nil>
	// age NSGreaterThanOrEqualToPredicateOperatorType 18
	// name NSBeginsWithPredicateOperatorType a
}
