/*
recorder: records Apple's NSPredicate answers on Mac OS X 10.4 and later, for spec/foundation/nspredicate/apple-answers/.

Usage: recorder requests.plist results.ndjson info.txt

requests.plist is a property list (XML or binary) {"requests": [...]}. The host has already dropped the predicates that would end the process. A request has

- id: letters, digits, "-", ":" and "." only
- format, and arguments for its placeholders, where {"$keypath": "..."} is the string for a %K. In place of a format there can be a view, {"nodes": [...]} as in spec/foundation/wire.md, for a predicate that is made with NSPredicate's constructors, or an expression, the format of an NSExpression whose value is asked for. The operand of a function is left out where it is null there.
- variables and object, which are what the predicate is evaluated with. No object is nil.
- substitute: when true, the predicate that predicateWithSubstitutionVariables: gives is described too. With variables left out it is called with nil.
- equal: the format of another predicate, to ask isEqual: about in both directions, or other: the view of one

A dictionary {"$nil-marker": true} anywhere in a value stands for NSNull, since property lists have no null, and {"$set": [...]} for an NSSet. {"$double": "-0"} is a number made with numberWithDouble:, {"$float": "0.1"} one made with numberWithFloat:, {"$decimal": "0.1"} an NSDecimalNumber, and {"$utf16": "d83d"} a string of those UTF-16 units, which can be half of a surrogate pair. A constant of a view that is NSNull is made with nil.

results.ndjson gets one line of JSON for each request, fsynced: {"id"} with

- parse: the reason of the exception, if the format doesn't parse, and nothing else then
- refused: the reason of the exception, if one of the constructors for a view raises, and nothing else then
- missing: a constructor that the view needs and the release hasn't got, and nothing else then. An expression has this too, before 10.6, but there it is read as the left side of a comparison, so it has the rest as well.
- tree: the predicate or expression as its public accessors describe it (see predicateNode), and text: its predicateFormat, or the description of an expression
- result: true or false, or value: what an expression gives (see valueNode), or raises: the reason of the exception
- substituted: {tree, text} or {raises}
- equal: [YES or NO each way], or {parse}, {refused} or {missing} for the other predicate
- crash: why, alone, when the request ended the process or timed out

Requests already in results.ndjson are skipped, so a run that dies part-way goes on where it stopped. inflight.txt (next to the results) holds the id being asked about; when a run finds an id there with no result, it records that id as crashed and moves on.

info.txt gets the Foundation version (NSFoundationVersionNumber), the OS version and build from /System/Library/CoreServices/SystemVersion.plist, and the architecture.

Manual retain/release, no blocks, no fast enumeration, no literals, no NSJSONSerialization, so it builds with gcc 4.0 and the 10.4u SDK. What that SDK doesn't declare is called by name, if the release has it.
*/
#import <Foundation/Foundation.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef BOOL (*EvalIMP)(id, SEL, id, id);
typedef id (*MakeIMP)(id, SEL, id, id, id);

// The name of the exception for a constructor that this release hasn't got, whose reason is the selector.
static NSString *const kMissing = @"RecorderMissing";

static int outfd = -1;
static char inflightLine[96];
static size_t inflightLen = 0;
static const char *inflightPath = NULL;

// Formats n into buf without stdio, for the signal handler. Returns the length.
static size_t fmtUInt(char *buf, unsigned long n) {
  char tmp[24];
  size_t i = 0, j;
  do {
    tmp[i++] = (char)('0' + n % 10);
    n /= 10;
  } while (n > 0 && i < sizeof(tmp));
  for (j = 0; j < i; j++) buf[j] = tmp[i - 1 - j];
  return i;
}

// Records the request in flight as crashed (or timed out on SIGALRM) and exits; the wrapper script starts the next run.
static void onSignal(int sig) {
  if (outfd >= 0 && inflightLen > 0) {
    char buf[192];
    size_t n = 0;
    const char *why = sig == SIGALRM ? "\",\"crash\":\"no answer in 30 s" : "\",\"crash\":\"signal ";
    memcpy(buf, inflightLine, inflightLen);
    n = inflightLen;
    memcpy(buf + n, why, strlen(why));
    n += strlen(why);
    if (sig != SIGALRM) n += fmtUInt(buf + n, (unsigned long)sig);
    memcpy(buf + n, "\"}\n", 3);
    n += 3;
    write(outfd, buf, n);
    fsync(outfd);
  }
  _exit(100 + sig);
}

static void appendString(NSMutableString *out, NSString *s) {
  unsigned i, n = (unsigned)[s length];
  [out appendString:@"\""];
  for (i = 0; i < n; i++) {
    unichar c = [s characterAtIndex:i];
    // half of a surrogate pair can't be written as UTF-8, so all of them are escaped, and so is everything a line can't hold
    if (c == '"' || c == '\\') {
      [out appendFormat:@"\\%C", c];
    } else if (c < 0x20 || (c >= 0x7f && c < 0xa0) || c == 0x2028 || c == 0x2029 || (c >= 0xd800 && c < 0xe000)) {
      [out appendFormat:@"\\u%04x", c];
    } else {
      [out appendFormat:@"%C", c];
    }
  }
  [out appendString:@"\""];
}

// A number that the recorder made itself, which is written without quotes.
@interface Plain : NSObject {
  NSString *text;
}
+ (id)plain:(NSString *)s;
- (NSString *)text;
@end

@implementation Plain
+ (id)plain:(NSString *)s {
  Plain *p = [[[Plain alloc] init] autorelease];
  p->text = [s copy];
  return p;
}
- (NSString *)text {
  return text;
}
- (void)dealloc {
  [text release];
  [super dealloc];
}
@end

static id integer(long n) {
  return [Plain plain:[NSString stringWithFormat:@"%ld", n]];
}

static id boolean(BOOL b) {
  return [Plain plain:b ? @"true" : @"false"];
}

// Writes what the recorder puts together: dictionaries, arrays, strings and Plain. The keys are sorted, so the same answer is the same text.
static void appendJSON(NSMutableString *out, id v) {
  if ([v isKindOfClass:[NSDictionary class]]) {
    NSArray *keys = [[v allKeys] sortedArrayUsingSelector:@selector(compare:)];
    unsigned i;
    [out appendString:@"{"];
    for (i = 0; i < [keys count]; i++) {
      if (i > 0) [out appendString:@","];
      appendString(out, [keys objectAtIndex:i]);
      [out appendString:@":"];
      appendJSON(out, [v objectForKey:[keys objectAtIndex:i]]);
    }
    [out appendString:@"}"];
  } else if ([v isKindOfClass:[NSArray class]]) {
    unsigned i;
    [out appendString:@"["];
    for (i = 0; i < [v count]; i++) {
      if (i > 0) [out appendString:@","];
      appendJSON(out, [v objectAtIndex:i]);
    }
    [out appendString:@"]"];
  } else if ([v isKindOfClass:[Plain class]]) {
    [out appendString:[v text]];
  } else {
    appendString(out, [v description]);
  }
}

static NSString *reasonOf(id e) {
  NSString *s = [e isKindOfClass:[NSException class]] ? [e reason] : [NSString stringWithFormat:@"not an NSException: %@", e];
  return s ? s : @"";
}

static NSMutableDictionary *node(id object) {
  NSMutableDictionary *d = [NSMutableDictionary dictionary];
  [d setObject:NSStringFromClass([object class]) forKey:@"class"];
  return d;
}

// What a method without arguments gives, for one that the SDK may not declare. nil if this release hasn't got it.
static id ask(id object, NSString *name) {
  SEL s = NSSelectorFromString(name);
  return [object respondsToSelector:s] ? [object performSelector:s] : nil;
}

static NSDictionary *predicateNode(NSPredicate *p);
static NSDictionary *expressionNode(NSExpression *e);

static NSArray *valueNodes(id collection);
static id value(id v);

/*
A constant: its family and its class, which decides how it prints. A number has its objCType, and whether it is one of the two booleans.
*/
static NSDictionary *valueNode(id v) {
  if (v == nil) return [NSDictionary dictionaryWithObject:@"nil" forKey:@"family"];
  if ([v isKindOfClass:[NSExpression class]]) return expressionNode(v);
  if ([v isKindOfClass:[NSPredicate class]]) return predicateNode(v);
  NSMutableDictionary *d = node(v);
  NSString *family = @"other";
  if (v == [NSNull null]) {
    family = @"null";
  } else if ([v isKindOfClass:[NSString class]]) {
    family = @"string";
    [d setObject:v forKey:@"value"];
  } else if ([v isKindOfClass:[NSNumber class]]) {
    BOOL is = v == [NSNumber numberWithBool:YES] || v == [NSNumber numberWithBool:NO];
    family = is ? @"boolean" : @"number";
    [d setObject:[NSString stringWithUTF8String:[v objCType]] forKey:@"type"];
    [d setObject:strchr("fd", [v objCType][0]) ? [NSString stringWithFormat:@"%.17g", [v doubleValue]] : [v stringValue] forKey:@"value"];
  } else if ([v isKindOfClass:[NSDate class]]) {
    family = @"date";
    [d setObject:[NSString stringWithFormat:@"%.17g", [v timeIntervalSinceReferenceDate]] forKey:@"value"];
  } else if ([v isKindOfClass:[NSData class]]) {
    NSMutableString *hex = [NSMutableString string];
    const unsigned char *bytes = [v bytes];
    unsigned i;
    for (i = 0; i < [v length]; i++) [hex appendFormat:@"%02x", bytes[i]];
    family = @"data";
    [d setObject:hex forKey:@"value"];
  } else if ([v isKindOfClass:[NSArray class]] || [v isKindOfClass:[NSSet class]]) {
    BOOL array = [v isKindOfClass:[NSArray class]];
    family = array ? @"array" : @"set";
    [d setObject:valueNodes(array ? v : [v allObjects]) forKey:@"value"];
  } else if ([v isKindOfClass:[NSDictionary class]]) {
    NSMutableDictionary *members = [NSMutableDictionary dictionary];
    NSArray *keys = [v allKeys];
    unsigned i;
    for (i = 0; i < [keys count]; i++) [members setObject:valueNode([v objectForKey:[keys objectAtIndex:i]]) forKey:[[keys objectAtIndex:i] description]];
    family = @"dictionary";
    [d setObject:members forKey:@"value"];
  }
  [d setObject:family forKey:@"family"];
  return d;
}

static NSArray *valueNodes(id collection) {
  NSMutableArray *a = [NSMutableArray array];
  unsigned i;
  for (i = 0; i < [collection count]; i++) [a addObject:valueNode([collection objectAtIndex:i])];
  return a;
}

// Puts what an accessor gives into a node, under its name. One that raises, or that the release hasn't got, is left out, but for the reason of the first.
static void put(NSMutableDictionary *d, id object, NSString *name) {
  @try {
    id v = ask(object, name);
    if (v == nil) return;
    if ([v isKindOfClass:[NSString class]]) {
      [d setObject:v forKey:name];
    } else if ([v isKindOfClass:[NSArray class]]) {
      [d setObject:valueNodes(v) forKey:name];
    } else {
      [d setObject:valueNode(v) forKey:name];
    }
  } @catch (id e) {
    [d setObject:[NSDictionary dictionaryWithObject:reasonOf(e) forKey:@"raises"] forKey:name];
  }
}

/*
An expression: its class and expressionType, and what the accessors for that type give. The numbers are NSExpressionType's: 0 constant, 1 SELF, 2 variable, 3 key path, 4 function, 5 to 7 the set operations, 13 subquery, 14 aggregate, 15 ANYKEY, 20 conditional. A type that isn't among them gets only its text.
*/
static NSDictionary *expressionNode(NSExpression *e) {
  NSMutableDictionary *d = node(e);
  long type = (long)[e expressionType];
  [d setObject:integer(type) forKey:@"type"];
  switch (type) {
    case 0:
      [d setObject:valueNode([e constantValue]) forKey:@"constantValue"];
      break;
    case 1:
    case 15:
      break;
    case 2:
      put(d, e, @"variable");
      break;
    case 3:
      put(d, e, @"keyPath");
      break;
    case 4:
      put(d, e, @"function");
      put(d, e, @"operand");
      put(d, e, @"arguments");
      break;
    case 5:
    case 6:
    case 7:
      put(d, e, @"leftExpression");
      put(d, e, @"rightExpression");
      break;
    case 13:
      put(d, e, @"collection");
      put(d, e, @"variable");
      put(d, e, @"predicate");
      break;
    case 14:
      put(d, e, @"collection");
      break;
    case 20:
      put(d, e, @"predicate");
      put(d, e, @"trueExpression");
      put(d, e, @"falseExpression");
      break;
    default:
      [d setObject:[e description] forKey:@"text"];
  }
  return d;
}

static NSDictionary *predicateNode(NSPredicate *p) {
  NSMutableDictionary *d = node(p);
  if ([p isKindOfClass:[NSCompoundPredicate class]]) {
    NSCompoundPredicate *c = (NSCompoundPredicate *)p;
    NSMutableArray *a = [NSMutableArray array];
    unsigned i;
    [d setObject:integer((long)[c compoundPredicateType]) forKey:@"compoundPredicateType"];
    for (i = 0; i < [[c subpredicates] count]; i++) [a addObject:predicateNode([[c subpredicates] objectAtIndex:i])];
    [d setObject:a forKey:@"subpredicates"];
  } else if ([p isKindOfClass:[NSComparisonPredicate class]]) {
    NSComparisonPredicate *c = (NSComparisonPredicate *)p;
    [d setObject:integer((long)[c predicateOperatorType]) forKey:@"predicateOperatorType"];
    [d setObject:integer((long)[c comparisonPredicateModifier]) forKey:@"comparisonPredicateModifier"];
    [d setObject:integer((long)[c options]) forKey:@"options"];
    [d setObject:expressionNode([c leftExpression]) forKey:@"leftExpression"];
    [d setObject:expressionNode([c rightExpression]) forKey:@"rightExpression"];
  }
  return d;
}

// describe adds a predicate's tree and text to an answer.
static void describe(NSMutableDictionary *answer, NSPredicate *p) {
  @try {
    [answer setObject:predicateNode(p) forKey:@"tree"];
  } @catch (id e) {
    [answer setObject:[NSDictionary dictionaryWithObject:reasonOf(e) forKey:@"raises"] forKey:@"tree"];
  }
  @try {
    [answer setObject:[p predicateFormat] forKey:@"text"];
  } @catch (id e) {
    [answer setObject:[NSDictionary dictionaryWithObject:reasonOf(e) forKey:@"raises"] forKey:@"text"];
  }
}

// marked is what a dictionary that stands for a value of another class stands for, or nil for one that is only a dictionary.
static id marked(NSDictionary *d) {
  id of;
  if ([d count] != 1) return nil;
  if ([d objectForKey:@"$nil-marker"] != nil) return [NSNull null];
  if ((of = [d objectForKey:@"$set"]) != nil) return [NSSet setWithArray:value(of)];
  // strtod, since -doubleValue of a string has no nan
  if ((of = [d objectForKey:@"$double"]) != nil) return [NSNumber numberWithDouble:strtod([of UTF8String], NULL)];
  if ((of = [d objectForKey:@"$float"]) != nil) return [NSNumber numberWithFloat:(float)strtod([of UTF8String], NULL)];
  if ((of = [d objectForKey:@"$decimal"]) != nil) return [NSDecimalNumber decimalNumberWithString:of];
  if ((of = [d objectForKey:@"$utf16"]) != nil) {
    NSMutableString *s = [NSMutableString string];
    unsigned i;
    for (i = 0; i + 4 <= [of length]; i += 4) {
      unichar c = (unichar)strtoul([[of substringWithRange:NSMakeRange(i, 4)] UTF8String], NULL, 16);
      [s appendString:[NSString stringWithCharacters:&c length:1]];
    }
    return [[s copy] autorelease];
  }
  return nil;
}

static BOOL hasMarker(id v) {
  if ([v isKindOfClass:[NSDictionary class]]) {
    NSDictionary *d = (NSDictionary *)v;
    if (marked(d) != nil) return YES;
    NSEnumerator *e = [d objectEnumerator];
    id x;
    while ((x = [e nextObject]) != nil)
      if (hasMarker(x)) return YES;
    return NO;
  }
  if ([v isKindOfClass:[NSArray class]]) {
    NSArray *a = (NSArray *)v;
    unsigned i;
    for (i = 0; i < [a count]; i++)
      if (hasMarker([a objectAtIndex:i])) return YES;
  }
  return NO;
}

/*
Replaces the dictionaries that stand for another value with it, recursively. Containers without a marker are returned as read from the property list, and rebuilt ones are immutable copies, so exception messages name the same immutable classes as a JSON-decoded snapshot does.
*/
static id value(id v) {
  if (!hasMarker(v)) return v;
  if ([v isKindOfClass:[NSDictionary class]]) {
    NSDictionary *d = (NSDictionary *)v;
    id of = marked(d);
    if (of != nil) return of;
    NSMutableDictionary *m = [NSMutableDictionary dictionaryWithCapacity:[d count]];
    NSEnumerator *e = [d keyEnumerator];
    id k;
    while ((k = [e nextObject]) != nil) [m setObject:value([d objectForKey:k]) forKey:k];
    return [[m copy] autorelease];
  }
  NSArray *a = (NSArray *)v;
  NSMutableArray *m = [NSMutableArray arrayWithCapacity:[a count]];
  unsigned i;
  for (i = 0; i < [a count]; i++) [m addObject:value([a objectAtIndex:i])];
  return [[m copy] autorelease];
}

static void writeLine(NSString *line) {
  NSData *d = [[line stringByAppendingString:@"\n"] dataUsingEncoding:NSUTF8StringEncoding];
  write(outfd, [d bytes], [d length]);
  fsync(outfd);
}

static NSArray *argumentsOf(NSArray *wanted) {
  NSMutableArray *arguments = [NSMutableArray array];
  unsigned i;
  for (i = 0; i < [wanted count]; i++) {
    id v = [wanted objectAtIndex:i];
    NSString *path = [v isKindOfClass:[NSDictionary class]] ? [v objectForKey:@"$keypath"] : nil;
    [arguments addObject:path ? (id)path : value(v)];
  }
  return arguments;
}

/*
Calls a constructor of NSExpression that the 10.4 SDK doesn't declare, with up to three arguments. The ones it hasn't got are passed anyway, which the calling conventions of all of these Macs allow.
*/
static id expression(NSString *name, id a, id b, id c) {
  SEL s = NSSelectorFromString(name);
  if (![NSExpression respondsToSelector:s]) [NSException raise:kMissing format:@"%@", name];
  return ((MakeIMP)[NSExpression methodForSelector:s])([NSExpression class], s, a, b, c);
}

// Ends the run for a request that isn't right, which would otherwise be recorded as an answer of NSPredicate's.
static void stop(NSString *why) {
  fprintf(stderr, "recorder: %s\n", [why UTF8String]);
  unlink(inflightPath);
  exit(2);
}

static id field(NSDictionary *fields, NSString *name) {
  id v = [fields objectForKey:name];
  if (v == nil) stop([NSString stringWithFormat:@"a node has no %@", name]);
  return v;
}

static int number(NSDictionary *fields, NSString *name) {
  return [field(fields, name) intValue];
}

static id nodeAt(NSArray *all, id place) {
  int i = [place intValue];
  if (i < 0 || (unsigned)i >= [all count]) stop([NSString stringWithFormat:@"there is no node %d before node %u", i, (unsigned)[all count]]);
  return [all objectAtIndex:(unsigned)i];
}

// The node of a view that a field of another one names, out of those that are made already.
static id at(NSArray *all, NSDictionary *fields, NSString *name) {
  return nodeAt(all, field(fields, name));
}

static NSArray *each(NSArray *all, NSDictionary *fields, NSString *name) {
  NSArray *places = field(fields, name);
  NSMutableArray *a = [NSMutableArray array];
  unsigned i;
  for (i = 0; i < [places count]; i++) [a addObject:nodeAt(all, [places objectAtIndex:i])];
  return a;
}

// The NSPredicate of a view, whose nodes are made one after the other, the last one being the whole.
static id made(NSDictionary *view) {
  NSArray *nodes = [view objectForKey:@"nodes"];
  NSMutableArray *all = [NSMutableArray array];
  unsigned i;
  for (i = 0; i < [nodes count]; i++) {
    NSString *kind = [[[nodes objectAtIndex:i] allKeys] objectAtIndex:0];
    NSDictionary *f = [[nodes objectAtIndex:i] objectForKey:kind];
    id one = nil;
    if ([kind isEqualToString:@"comparison"]) {
      one = [NSComparisonPredicate predicateWithLeftExpression:at(all, f, @"left_expression") rightExpression:at(all, f, @"right_expression") modifier:(NSComparisonPredicateModifier)number(f, @"comparison_predicate_modifier") type:(NSPredicateOperatorType)number(f, @"predicate_operator_type") options:(unsigned)number(f, @"options")];
    } else if ([kind isEqualToString:@"compound"]) {
      one = [[[NSCompoundPredicate alloc] initWithType:(NSCompoundPredicateType)number(f, @"compound_predicate_type") subpredicates:each(all, f, @"subpredicates")] autorelease];
    } else if ([kind isEqualToString:@"constant"]) {
      one = [NSPredicate predicateWithValue:[field(f, @"value") boolValue]];
    } else if ([kind isEqualToString:@"constant_value"]) {
      id v = value(field(f, @"constant_value"));
      one = [NSExpression expressionForConstantValue:v == [NSNull null] ? nil : v];
    } else if ([kind isEqualToString:@"evaluated_object"]) {
      one = [NSExpression expressionForEvaluatedObject];
    } else if ([kind isEqualToString:@"variable"]) {
      one = [NSExpression expressionForVariable:field(f, @"variable")];
    } else if ([kind isEqualToString:@"key_path"]) {
      one = [NSExpression expressionForKeyPath:field(f, @"key_path")];
    } else if ([kind isEqualToString:@"function"] && [f objectForKey:@"operand"] == nil) {
      one = [NSExpression expressionForFunction:field(f, @"function") arguments:each(all, f, @"arguments")];
    } else if ([kind isEqualToString:@"function"]) {
      one = expression(@"expressionForFunction:selectorName:arguments:", at(all, f, @"operand"), field(f, @"function"), each(all, f, @"arguments"));
    } else if ([kind isEqualToString:@"aggregate"]) {
      one = expression(@"expressionForAggregate:", each(all, f, @"collection"), nil, nil);
    } else if ([kind isEqualToString:@"subquery"]) {
      one = expression(@"expressionForSubquery:usingIteratorVariable:predicate:", at(all, f, @"collection"), field(f, @"variable"), at(all, f, @"predicate"));
    } else if ([kind isEqualToString:@"union_set"] || [kind isEqualToString:@"intersect_set"] || [kind isEqualToString:@"minus_set"]) {
      NSString *name = [kind isEqualToString:@"union_set"] ? @"expressionForUnionSet:with:" : [kind isEqualToString:@"minus_set"] ? @"expressionForMinusSet:with:" : @"expressionForIntersectSet:with:";
      one = expression(name, at(all, f, @"left_expression"), at(all, f, @"right_expression"), nil);
    } else if ([kind isEqualToString:@"any_key"]) {
      one = expression(@"expressionForAnyKey", nil, nil, nil);
    } else if ([kind isEqualToString:@"conditional"]) {
      one = expression(@"expressionForConditional:trueExpression:falseExpression:", at(all, f, @"predicate"), at(all, f, @"true_expression"), at(all, f, @"false_expression"));
    } else {
      stop([NSString stringWithFormat:@"there is no constructor for %@", kind]);
    }
    if (one == nil) [NSException raise:NSInvalidArgumentException format:@"the constructor for %@ gave nil", kind];
    [all addObject:one];
  }
  return [all lastObject];
}

// Puts why something couldn't be made into an answer: missing for a constructor that isn't there, or else kind.
static void putFailure(NSMutableDictionary *answer, id e, NSString *kind) {
  BOOL missing = [e isKindOfClass:[NSException class]] && [[e name] isEqualToString:kMissing];
  [answer setObject:reasonOf(e) forKey:missing ? @"missing" : kind];
}

/*
The NSExpression of a format. Releases before 10.6 can't make one, though they evaluate one, so there it is the left side of the comparison of it with 1, which is what later releases parse as well.
*/
static NSExpression *expressionOf(NSString *format, NSArray *arguments, NSMutableDictionary *answer) {
  NSString *name = @"expressionWithFormat:argumentArray:";
  if ([NSExpression respondsToSelector:NSSelectorFromString(name)]) return expression(name, format, arguments, nil);
  [answer setObject:name forKey:@"missing"];
  NSPredicate *p = [NSPredicate predicateWithFormat:[NSString stringWithFormat:@"(%@) == 1", format] argumentArray:arguments];
  if (![p isKindOfClass:[NSComparisonPredicate class]]) [NSException raise:NSInvalidArgumentException format:@"the format isn't an expression"];
  return [(NSComparisonPredicate *)p leftExpression];
}

static NSDictionary *valueOfExpression(NSDictionary *r) {
  NSMutableDictionary *answer = [NSMutableDictionary dictionaryWithObject:[r objectForKey:@"id"] forKey:@"id"];
  NSExpression *volatile e = nil;
  @try {
    e = expressionOf([r objectForKey:@"expression"], argumentsOf([r objectForKey:@"arguments"]), answer);
  } @catch (id x) {
    [answer setObject:reasonOf(x) forKey:@"parse"];
    return answer;
  }
  @try {
    [answer setObject:expressionNode(e) forKey:@"tree"];
    [answer setObject:[e description] forKey:@"text"];
  } @catch (id x) {
    [answer setObject:[NSDictionary dictionaryWithObject:reasonOf(x) forKey:@"raises"] forKey:@"text"];
  }
  @try {
    NSDictionary *variables = value([r objectForKey:@"variables"]);
    NSMutableDictionary *context = variables ? [[variables mutableCopy] autorelease] : [NSMutableDictionary dictionary];
    [answer setObject:valueNode([e expressionValueWithObject:value([r objectForKey:@"object"]) context:context]) forKey:@"value"];
  } @catch (id x) {
    [answer setObject:reasonOf(x) forKey:@"raises"];
  }
  return answer;
}

static NSDictionary *answerTo(NSDictionary *r) {
  if ([r objectForKey:@"expression"] != nil) return valueOfExpression(r);
  NSMutableDictionary *answer = [NSMutableDictionary dictionaryWithObject:[r objectForKey:@"id"] forKey:@"id"];
  NSDictionary *variables = value([r objectForKey:@"variables"]);
  id object = value([r objectForKey:@"object"]);
  // volatile: i386 Objective-C exceptions are setjmp/longjmp based, so locals set inside @try or @catch must not live in registers.
  NSPredicate *volatile p = nil;
  NSDictionary *view = [r objectForKey:@"view"];
  @try {
    p = view ? made(view) : [NSPredicate predicateWithFormat:[r objectForKey:@"format"] argumentArray:argumentsOf([r objectForKey:@"arguments"])];
  } @catch (id e) {
    putFailure(answer, e, view ? @"refused" : @"parse");
    return answer;
  }
  describe(answer, p);
  @try {
    SEL evaluate = NSSelectorFromString(@"evaluateWithObject:substitutionVariables:");
    NSDictionary *bound = variables ? variables : [NSDictionary dictionary];
    BOOL result;
    if ([p respondsToSelector:evaluate]) {
      // Called through its IMP, since the 10.4 SDK doesn't declare it (an undeclared method would be assumed to return id).
      EvalIMP f = (EvalIMP)[p methodForSelector:evaluate];
      result = f(p, evaluate, object, bound);
    } else {
      result = [[p predicateWithSubstitutionVariables:bound] evaluateWithObject:object];
    }
    [answer setObject:boolean(result) forKey:@"result"];
  } @catch (id e) {
    [answer setObject:reasonOf(e) forKey:@"raises"];
  }
  if ([[r objectForKey:@"substitute"] boolValue]) {
    NSMutableDictionary *substituted = [NSMutableDictionary dictionary];
    @try {
      describe(substituted, [p predicateWithSubstitutionVariables:variables]);
    } @catch (id e) {
      [substituted setObject:reasonOf(e) forKey:@"raises"];
    }
    [answer setObject:substituted forKey:@"substituted"];
  }
  NSDictionary *otherView = [r objectForKey:@"other"];
  if ([r objectForKey:@"equal"] != nil || otherView != nil) {
    @try {
      NSPredicate *other = otherView ? made(otherView) : [NSPredicate predicateWithFormat:[r objectForKey:@"equal"] argumentArray:[NSArray array]];
      [answer setObject:[NSArray arrayWithObjects:boolean([p isEqual:other]), boolean([other isEqual:p]), nil] forKey:@"equal"];
    } @catch (id e) {
      NSMutableDictionary *failed = [NSMutableDictionary dictionary];
      putFailure(failed, e, otherView ? @"refused" : @"parse");
      [answer setObject:failed forKey:@"equal"];
    }
  }
  return answer;
}

static void writeInfo(const char *path) {
  NSMutableString *s = [NSMutableString string];
  NSDictionary *sv = [NSDictionary dictionaryWithContentsOfFile:@"/System/Library/CoreServices/SystemVersion.plist"];
  [s appendFormat:@"foundation=%.2f\n", NSFoundationVersionNumber];
  [s appendFormat:@"product_version=%@\n", [sv objectForKey:@"ProductVersion"]];
  [s appendFormat:@"product_build=%@\n", [sv objectForKey:@"ProductBuildVersion"]];
#if defined(__arm64__)
  [s appendString:@"arch=arm64\n"];
#elif defined(__x86_64__)
  [s appendString:@"arch=x86_64\n"];
#elif defined(__i386__)
  [s appendString:@"arch=i386\n"];
#elif defined(__ppc64__)
  [s appendString:@"arch=ppc64\n"];
#elif defined(__ppc__)
  [s appendString:@"arch=ppc\n"];
#else
  [s appendString:@"arch=unknown\n"];
#endif
  [s appendFormat:@"pointer_bits=%u\n", (unsigned)(sizeof(void *) * 8)];
  [s appendFormat:@"has_evaluateWithObject_substitutionVariables=%d\n", (int)[NSPredicate instancesRespondToSelector:NSSelectorFromString(@"evaluateWithObject:substitutionVariables:")]];
  [[s dataUsingEncoding:NSUTF8StringEncoding] writeToFile:[NSString stringWithUTF8String:path] atomically:YES];
}

int main(int argc, char **argv) {
  NSAutoreleasePool *pool = [[NSAutoreleasePool alloc] init];
  if (argc != 4) {
    fprintf(stderr, "usage: recorder requests.plist results.ndjson info.txt\n");
    return 2;
  }
  writeInfo(argv[3]);

  NSString *errDesc = nil;
  NSPropertyListFormat fmtKind;
  NSData *in = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:argv[1]]];
  NSDictionary *plist = in ? [NSPropertyListSerialization propertyListFromData:in mutabilityOption:NSPropertyListImmutable format:&fmtKind errorDescription:&errDesc] : nil;
  NSArray *requests = [plist objectForKey:@"requests"];
  if (requests == nil) {
    fprintf(stderr, "recorder: can't read requests from %s\n", argv[1]);
    return 2;
  }

  // Ids already answered, from earlier runs.
  NSString *resultsPath = [NSString stringWithUTF8String:argv[2]];
  NSMutableSet *done = [NSMutableSet set];
  // a pool of its own, as the results of a whole run and their lines are several times the size of the file
  NSAutoreleasePool *earlier = [[NSAutoreleasePool alloc] init];
  NSString *prev = [NSString stringWithContentsOfFile:resultsPath encoding:NSUTF8StringEncoding error:NULL];
  if (prev != nil) {
    NSArray *lines = [prev componentsSeparatedByString:@"\n"];
    unsigned i;
    for (i = 0; i < [lines count]; i++) {
      NSArray *f = [[lines objectAtIndex:i] componentsSeparatedByString:@"\""];
      // {"id":"...", with the id first where a crash was recorded and anywhere where it wasn't
      unsigned at = (unsigned)[f indexOfObject:@"id"];
      if (at != (unsigned)NSNotFound && at + 2 < [f count]) [done addObject:[f objectAtIndex:at + 2]];
    }
  }
  [earlier release];

  outfd = open(argv[2], O_WRONLY | O_APPEND | O_CREAT, 0644);
  if (outfd < 0) {
    perror("recorder: results");
    return 2;
  }
  NSString *inflightFile = [[resultsPath stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"inflight.txt"];
  inflightPath = [inflightFile fileSystemRepresentation];
  NSString *last = [NSString stringWithContentsOfFile:inflightFile encoding:NSUTF8StringEncoding error:NULL];
  last = [last stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
  if ([last length] > 0 && ![done containsObject:last]) {
    writeLine([NSString stringWithFormat:@"{\"id\":\"%@\",\"crash\":\"the process ended\"}", last]);
    [done addObject:last];
  }

  signal(SIGSEGV, onSignal);
  signal(SIGBUS, onSignal);
  signal(SIGILL, onSignal);
  signal(SIGFPE, onSignal);
  signal(SIGABRT, onSignal);
  signal(SIGTRAP, onSignal);
  signal(SIGALRM, onSignal);

  unsigned count = 0, i;
  for (i = 0; i < [requests count]; i++) {
    NSAutoreleasePool *inner = [[NSAutoreleasePool alloc] init];
    NSDictionary *r = [requests objectAtIndex:i];
    NSString *rid = [[r objectForKey:@"id"] description];
    if ([done containsObject:rid]) {
      [inner release];
      continue;
    }
    const char *ridC = [rid UTF8String];
    int fd = open(inflightPath, O_WRONLY | O_TRUNC | O_CREAT, 0644);
    if (fd >= 0) {
      write(fd, ridC, strlen(ridC));
      fsync(fd);
      close(fd);
    }
    inflightLen = (size_t)snprintf(inflightLine, sizeof(inflightLine), "{\"id\":\"%s", ridC);
    if (inflightLen >= sizeof(inflightLine)) inflightLen = sizeof(inflightLine) - 1;
    alarm(30);

    NSMutableString *line = [NSMutableString string];
    appendJSON(line, answerTo(r));
    alarm(0);
    writeLine(line);
    inflightLen = 0;
    count++;
    [inner release];
  }
  unlink(inflightPath);
  close(outfd);
  fprintf(stderr, "recorder: %u answered this run, %u requests in total\n", count, (unsigned)[requests count]);
  [pool release];
  return 0;
}
