package net.keeley.moof.foundation;

import java.util.ArrayList;
import com.fasterxml.jackson.databind.JsonNode;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/**
Apple's NSExpression: a side of an {@link NSComparisonPredicate}, or a value of its own. It never changes and is safe for concurrent use.

{@link #expressionType()} says what it is, and so which of the other accessors it has. The rest throw {@link UnsupportedOperationException}, where Apple's raise.

<pre>{@code
NSExpression e = NSExpression.expressionWithFormat("price * %@", List.of(3));
Object total = e.expressionValueWithObject(Map.of("price", 4)); // 12L
}</pre>

{@code equals} and {@code hashCode} are strict: the integer 1, the real 1.0 and {@code true} are three different constants. An expression that the library couldn't compile can still be made, looked at and compared, and it is using it that fails.
*/
public final class NSExpression extends ViewNode {
  private final ViewKinds kind;
  private final Object[] fields;
  // the release that it was read or handed out for, which toString() prints for, and null for one made from parts
  private final String release;
  // what the library said of the text of what it was read from, set before anything else has it
  List<Warning> textWarnings = List.of();

  NSExpression(ViewKinds kind, Object[] fields) {
    this(kind, fields, null);
  }

  NSExpression(ViewKinds kind, Object[] fields, String release) {
    this.kind = kind;
    this.fields = fields;
    this.release = release;
  }

  /** {@code expressionWithFormat:} without arguments. See {@link #expressionWithFormat(String, List, String)}. */
  public static NSExpression expressionWithFormat(String format) {
    return expressionWithFormat(format, null, null);
  }

  /** {@code expressionWithFormat:argumentArray:} for the default release. See {@link #expressionWithFormat(String, List, String)}. */
  public static NSExpression expressionWithFormat(String format, List<?> argumentArray) {
    return expressionWithFormat(format, argumentArray, null);
  }

  /**
  {@code expressionWithFormat:argumentArray:} for a macOS release.

  @param argumentArray the values for %K (use {@link KeyPath}), %@ and the other placeholders, in order; null is none
  @param release the macOS release to read the format as, by name, build or version; null or empty means the default
  @throws PredicateFormatException if the format is wrong or is a predicate, or the release doesn't parse it or isn't one
  */
  public static NSExpression expressionWithFormat(String format, List<?> argumentArray, String release) {
    StringBuilder b = new StringBuilder();
    Calls.writeFormat(b, Objects.requireNonNull(format, "format"), argumentArray);
    Calls.writeRelease(b, release);
    JsonNode response = Calls.call("expression", b.append('}').toString());
    if (response.has("error")) {
      throw Calls.failure(Calls.readError(response.get("error")), Calls.readWarnings(response));
    }
    // what is said of its text, which a predicate that is made with it keeps
    if (Views.read(response.path("view"), response.path("release").asText(), Calls.readWarnings(response, "text_warnings")) instanceof NSExpression e) {
      return e;
    }
    throw new LibraryException("moof: unreadable response: not an expression");
  }

  /**
  {@code expressionForConstantValue:}. The value is copied.

  @param value null, a Boolean, a String, an integer that fits a long, a Double or Float, an {@link java.time.Instant}, a byte array, or a List, a Set or a Map with String keys of these
  @throws IllegalArgumentException if it is of another type
  */
  public static NSExpression expressionForConstantValue(Object value) {
    return new NSExpression(ViewKinds.CONSTANT_VALUE, new Object[] {Views.Constant.of(value)});
  }

  /** {@code expressionForEvaluatedObject}: SELF. */
  public static NSExpression expressionForEvaluatedObject() {
    return new NSExpression(ViewKinds.EVALUATED_OBJECT, new Object[0]);
  }

  /** {@code expressionForVariable:}: $string. */
  public static NSExpression expressionForVariable(String string) {
    return new NSExpression(ViewKinds.VARIABLE, new Object[] {Objects.requireNonNull(string, "string")});
  }

  /** {@code expressionForKeyPath:}. The path is taken as it is: {@code b c} is the key "b c". */
  public static NSExpression expressionForKeyPath(String keyPath) {
    return new NSExpression(ViewKinds.KEY_PATH, new Object[] {Objects.requireNonNull(keyPath, "keyPath")});
  }

  /** {@code expressionForFunction:arguments:}, such as {@code count:} or {@code add:to:}. */
  public static NSExpression expressionForFunction(String name, List<NSExpression> arguments) {
    return function(null, name, arguments);
  }

  /** {@code expressionForFunction:selectorName:arguments:}, which sends the selector to what the target is. */
  public static NSExpression expressionForFunction(NSExpression target, String selectorName, List<NSExpression> arguments) {
    return function(Objects.requireNonNull(target, "target"), selectorName, arguments);
  }

  private static NSExpression function(NSExpression operand, String name, List<NSExpression> arguments) {
    Objects.requireNonNull(name, "name");
    // NSPredicate writes it as a FUNCTION, and the key path of a format, which has none here, as one
    String className = operand != null && name.equals("valueForKeyPath:") ? "NSFunctionExpression" : null;
    return new NSExpression(ViewKinds.FUNCTION, new Object[] {name, operand, List.copyOf(Objects.requireNonNull(arguments, "arguments")), className});
  }

  /** {@code expressionForAggregate:}: {@code {...}}. */
  public static NSExpression expressionForAggregate(List<NSExpression> subexpressions) {
    return new NSExpression(ViewKinds.AGGREGATE, new Object[] {List.copyOf(Objects.requireNonNull(subexpressions, "subexpressions"))});
  }

  /** {@code expressionForSubquery:usingIteratorVariable:predicate:}. */
  public static NSExpression expressionForSubquery(NSExpression expression, String iteratorVariable, NSPredicate predicate) {
    return new NSExpression(ViewKinds.SUBQUERY,
        new Object[] {Objects.requireNonNull(expression, "expression"), Objects.requireNonNull(iteratorVariable, "iteratorVariable"), Objects.requireNonNull(predicate, "predicate")});
  }

  /** {@code expressionForUnionSet:with:}. */
  public static NSExpression expressionForUnionSet(NSExpression left, NSExpression right) {
    return set(ViewKinds.UNION_SET, left, right);
  }

  /** {@code expressionForIntersectSet:with:}. */
  public static NSExpression expressionForIntersectSet(NSExpression left, NSExpression right) {
    return set(ViewKinds.INTERSECT_SET, left, right);
  }

  /** {@code expressionForMinusSet:with:}. */
  public static NSExpression expressionForMinusSet(NSExpression left, NSExpression right) {
    return set(ViewKinds.MINUS_SET, left, right);
  }

  private static NSExpression set(ViewKinds kind, NSExpression left, NSExpression right) {
    return new NSExpression(kind, new Object[] {Objects.requireNonNull(left, "left"), Objects.requireNonNull(right, "right")});
  }

  /** {@code expressionForConditional:trueExpression:falseExpression:}. Apple added it in Mac OS X 10.11, and a predicate for an older release than 10.6 throws constructor-unavailable. The predicate is for the release of the one that this ends up in, whatever its own. */
  public static NSExpression expressionForConditional(NSPredicate predicate, NSExpression trueExpression, NSExpression falseExpression) {
    return new NSExpression(ViewKinds.CONDITIONAL,
        new Object[] {Objects.requireNonNull(predicate, "predicate"), Objects.requireNonNull(trueExpression, "trueExpression"), Objects.requireNonNull(falseExpression, "falseExpression")});
  }

  /** {@code expressionForAnyKey}. It is for searches with Spotlight, and can't be evaluated. */
  public static NSExpression expressionForAnyKey() {
    return new NSExpression(ViewKinds.ANY_KEY, new Object[0]);
  }

  /** {@code expressionType}. A class that isn't in Apple's headers has its own number. */
  public NSExpressionType expressionType() {
    return kind.expressionType < 0 ? (NSExpressionType) field("expression_type") : NSExpressionType.of(kind.expressionType);
  }

  private Object get(String name) {
    int i = indexOf(name);
    if (i < 0) {
      throw new UnsupportedOperationException("moof: an expression of the type " + expressionType() + " doesn't have that");
    }
    return fields[i];
  }

  /** {@code constantValue}, as a copy: a Long for an integer, a Double for a real. Its lists, sets and maps can't be changed, and a set has its items as the constant has them: as you gave them to one that you made. */
  public Object constantValue() {
    return ((Views.Constant) get("constant_value")).value();
  }

  /** {@code keyPath}. */
  public String keyPath() {
    return (String) get("key_path");
  }

  /** {@code variable}: of a variable, or of a subquery. */
  public String variable() {
    return (String) get("variable");
  }

  /** {@code function}: the name of the selector. */
  public String function() {
    return (String) get("function");
  }

  /** {@code operand}: what a function is sent to, or null for one of NSPredicate's own. */
  public NSExpression operand() {
    return handedOut((NSExpression) get("operand"));
  }

  /** {@code arguments} of a function. */
  @SuppressWarnings("unchecked")
  public List<NSExpression> arguments() {
    return handedOut((List<NSExpression>) get("arguments"));
  }

  /** {@code collection}: a {@code List<NSExpression>} for an aggregate, and an NSExpression for a subquery. */
  @SuppressWarnings("unchecked")
  public Object collection() {
    Object collection = get("collection");
    return collection instanceof NSExpression e ? handedOut(e) : handedOut((List<NSExpression>) collection);
  }

  /** The expression as one of a release, which is a new object only where it isn't one already. */
  NSExpression at(String release) {
    if (release.equals(this.release)) {
      return this;
    }
    NSExpression copy = new NSExpression(kind, fields, release);
    copy.textWarnings = textWarnings;
    return copy;
  }

  // what an expression is made of is for the release that it has, if it has one
  private NSExpression handedOut(NSExpression part) {
    return release == null || part == null ? part : part.at(release);
  }

  private List<NSExpression> handedOut(List<NSExpression> parts) {
    return release == null ? parts : parts.stream().map(this::handedOut).toList();
  }

  /** {@code predicate}: of a subquery or a conditional. */
  public NSPredicate predicate() {
    return (NSPredicate) get("predicate");
  }

  /** {@code leftExpression} of a set expression. */
  public NSExpression leftExpression() {
    return handedOut((NSExpression) get("left_expression"));
  }

  /** {@code rightExpression} of a set expression. */
  public NSExpression rightExpression() {
    return handedOut((NSExpression) get("right_expression"));
  }

  /** {@code trueExpression} of a conditional. */
  public NSExpression trueExpression() {
    return handedOut((NSExpression) get("true_expression"));
  }

  /** {@code falseExpression} of a conditional. */
  public NSExpression falseExpression() {
    return handedOut((NSExpression) get("false_expression"));
  }

  /** The class of an expression that isn't one of Apple's public ones: {@code NSKeyPathSpecifierExpression}, {@code NSSymbolicExpression} or {@code NSVariableAssignmentExpression}. A {@code valueForKeyPath:} that was made with its selector has {@code NSFunctionExpression}, and any other function has null. */
  public String className() {
    return (String) get("class_name");
  }

  /** What such an expression has: the keys of a specifier, FIRST, LAST or SIZE, or the text of an assignment. */
  public String text() {
    return (String) get("text");
  }

  /** {@code expressionValueWithObject:context:} without a context. */
  public Object expressionValueWithObject(Object object) {
    return expressionValueWithObject(object, EvalOptions.NONE, null);
  }

  /**
  {@code expressionValueWithObject:context:}. {@link #expressionValueWithObject(Object, EvalOptions, String)} also takes a time and a release.

  @param context the values of $name; null is none
  @return the value, as {@link #constantValue} has them
  @throws PredicateEvaluationException where NSExpression would raise an exception
  @throws PredicateFormatException if the expression can't be compiled
  @throws IllegalArgumentException if the object or a variable can't be encoded
  */
  public Object expressionValueWithObject(Object object, Map<String, ?> context) {
    EvalOptions options = context == null ? EvalOptions.NONE : EvalOptions.builder().variables(context).build();
    return expressionValueWithObject(object, options, null);
  }

  /** {@link #expressionValueWithObject(Object, Map)}, with the variables of the options as the context. */
  public Object expressionValueWithObject(Object object, EvalOptions options) {
    return expressionValueWithObject(object, options, null);
  }

  /**
  {@link #expressionValueWithObject(Object, Map)} on a macOS release, with the time and the seed of {@link EvalOptions}. An expression has no release of its own, so give the one it was made for.

  @param release the macOS release to behave as, by name, build or version; null or empty means the default
  */
  public Object expressionValueWithObject(Object object, EvalOptions options, String release) {
    Objects.requireNonNull(options, "options");
    StringBuilder b = new StringBuilder("{\"view\":").append(Views.text(this));
    Calls.writeObject(b, object);
    if (options.variables != null) {
      Calls.writeVariables(b, options.variables);
    }
    Calls.writeNow(b, options.now);
    Calls.writeRelease(b, release);
    b.append(Calls.seed(options.random, 0)).append('}');
    JsonNode response = Calls.call("expression_value", b.toString());
    if (response.has("error")) {
      throw Calls.failure(Calls.readError(response.get("error")), Calls.readWarnings(response));
    }
    JsonNode value = response.path("value");
    try {
      return NSPredicate.readValue(value);
    } catch (PredicateFormatException e) {
      // a date that can't be read, which here is what is wrong with the evaluation
      PredicateError error = new PredicateError(ErrorCode.REQUEST_INVALID.code(), e.error().message(), "evaluate", null);
      throw new PredicateEvaluationException(error, e.warnings());
    }
  }

  /** A hash that is the same for expressions that are equal, in every process and in every language of the library. */
  public long hash() {
    return Views.hash(this);
  }

  @Override
  public boolean equals(Object other) {
    return other instanceof NSExpression e && Views.same(this, e);
  }

  @Override
  public int hashCode() {
    return Long.hashCode(hash());
  }

  /**
  The notes about {@link #toString}, which is the description: text-unconfirmed where no recording shows that NSExpression has that text, and text-differs where it is known to have another one. One made from others keeps their text-differs.

  @throws FoundationException for an expression that NSExpression can't have
  */
  public List<Warning> predicateFormatWarnings() {
    List<Warning> warnings = new ArrayList<>(Calls.readWarnings(appleText()));
    for (Warning w : NSPredicate.differencesOf(this)) {
      if (!warnings.contains(w)) {
        warnings.add(w);
      }
    }
    return List.copyOf(warnings);
  }

  private JsonNode appleText() {
    StringBuilder b = new StringBuilder("{\"view\":").append(Views.text(this));
    Calls.writeRelease(b, release);
    JsonNode response = Calls.call("predicate_format", b.append('}').toString());
    if (response.has("error")) {
      throw Calls.failure(Calls.readError(response.get("error")), Calls.readWarnings(response));
    }
    return response;
  }

  /** {@code description}, the text that NSExpression has on the release that the expression was read for, or the default one for one made from parts. One that has none says why. */
  @Override
  public String toString() {
    try {
      return appleText().path("format").asText();
    } catch (FoundationException e) {
      return "NSExpression[" + expressionType() + ": " + e.getMessage() + "]";
    }
  }

  @Override
  ViewKinds kind() {
    return kind;
  }

  @Override
  Object[] fields() {
    return fields;
  }
}
