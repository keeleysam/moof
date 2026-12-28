/*
compare puts the same questions to Apple's NSPredicate and to this library, in one process, and prints where they differ.

Usage: compare questions.ndjson [release], or compare questions.ndjson timing [release] to measure how long both take (see measure)

A line of questions.ndjson is {"id", "request", "listed"?, "listed text"?, "listed answer"?} (`spec-tool questions`), where request is the text of a request of spec/foundation/wire.md without a release. A request can have a view in place of a format, for a predicate made with NSPredicate's constructors, and then "other", another view, or "other_format", to compare it with. Or it has an "expression", the format of one, whose value is asked for. Where only_text is true, the text is all that is compared. Where "large" is true, the predicate is evaluated on its object, on the one of the line {"large"} that comes before all questions, and on the first again. The library behaves as the macOS this runs on, unless another release is named.

A question can take too long, or end the process, so they are answered by a worker, which is this program again (compare questions.ndjson release worker first last). It writes a line for each question when it has the answers. Where it dies or hangs, the parent counts that as NSPredicate's answer and starts another worker after that question.

What is compared for each question:
- the outcome: true, false, the value of an expression, doesn't parse, raises, or ends the process;
- where both parse it, whether the library's canonical format is equal to the original for NSPredicate (isEqual:). A format for a predicate that was made from a view can be another one for it, so there it is whether the two give the same answer;
- where there is another predicate, whether the two are equal (isEqual:);
- where both have it, the text: predicateFormat, or the description of an expression;
- what both make of NSPredicate's own text when they read it again, as the text of that.
*/
#import <Foundation/Foundation.h>
#include <mach/mach_time.h>
#include <mach-o/dyld.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <sys/sysctl.h>
#include <sys/wait.h>
#include <unistd.h>

#include "moof.h"

extern char **environ;

// A question NSPredicate takes longer than this over counts as one that ends the process.
static const unsigned kSeconds = 10;

static NSString *text(uint8_t *answer, size_t length) {
  if (answer == NULL) {
    fprintf(stderr, "compare: the library had a bug and gave no answer\n");
    exit(2);
  }
  NSString *s = [[NSString alloc] initWithBytes:answer length:length encoding:NSUTF8StringEncoding];
  moof_free(answer, length);
  return s;
}

static NSDictionary *call(const char *op, NSDictionary *request) {
  NSData *d = [NSJSONSerialization dataWithJSONObject:request options:0 error:NULL];
  size_t length = 0;
  uint8_t *a = moof_call_json((const uint8_t *)op, strlen(op), d.bytes, d.length, &length);
  return [NSJSONSerialization JSONObjectWithData:[text(a, length) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
}

static BOOL recorded(NSString *version) {
  size_t length = 0;
  uint8_t *a = moof_releases_json(&length);
  NSArray *releases = [NSJSONSerialization JSONObjectWithData:[text(a, length) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
  return [[releases valueForKey:@"macos"] containsObject:version];
}

static double microseconds(uint64_t ticks) {
  static mach_timebase_info_data_t base;
  if (base.denom == 0) mach_timebase_info(&base);
  return (double)ticks * base.numer / base.denom / 1000;
}

// A Given is an object of a class that the library doesn't know. It is equal to one with its number, and has the keys that the request says.
@interface Given : NSObject
@property NSDictionary *wire;
@end

static id value(id wire);

@implementation Given
- (BOOL)isEqual:(id)other {
  return [other isKindOfClass:Given.class] && [self.wire[@"id"] isEqual:[other wire][@"id"]];
}
- (NSUInteger)hash {
  return [self.wire[@"id"] hash];
}
- (id)valueForUndefinedKey:(NSString *)key {
  id v = self.wire[@"keys"][@"dictionary"][key];
  if (v == nil) return [super valueForUndefinedKey:key];
  return v == NSNull.null ? nil : value(v);
}
@end

// An OrderedGiven also has a place among those of its type.
@interface OrderedGiven : Given
@end

@implementation OrderedGiven
- (NSComparisonResult)compare:(OrderedGiven *)other {
  if (![other isKindOfClass:OrderedGiven.class]) [other doesNotRecognizeSelector:_cmd];
  return [self.wire[@"order"] compare:other.wire[@"order"] options:NSLiteralSearch];
}
@end

// inOrder are the items of a set in the library's order: null, numbers, text, and then the others as they are.
static NSArray *inOrder(NSArray *items) {
  int (^kind)(id) = ^(id v) {
    return v == NSNull.null ? 0 : [v isKindOfClass:NSNumber.class] ? 1 : [v isKindOfClass:NSString.class] ? 2 : 3;
  };
  return [items sortedArrayWithOptions:NSSortStable usingComparator:^NSComparisonResult(id a, id b) {
    int k = kind(a), l = kind(b);
    if (k != l) return k < l ? NSOrderedAscending : NSOrderedDescending;
    return k == 1 ? [a compare:b] : k == 2 ? [a compare:b options:NSLiteralSearch] : NSOrderedSame;
  }];
}

// listed says whether the sets that are made give their items in the library's order.
static BOOL listed = NO;

// A ListedUnion is the set that UNION, INTERSECT and MINUS change, which gives its items in the library's order.
@interface ListedUnion : NSMutableSet
@end

@implementation ListedUnion {
  NSMutableArray *_items;
  NSMutableSet *_set;
}
- (instancetype)initWithCapacity:(NSUInteger)count {
  if ((self = [super init])) {
    _items = [NSMutableArray array];
    _set = [[NSMutableSet alloc] initWithCapacity:count];
  }
  return self;
}
- (instancetype)initWithObjects:(const id[])objects count:(NSUInteger)count {
  if ((self = [self initWithCapacity:count]))
    for (NSUInteger i = 0; i < count; i++) [self addObject:objects[i]];
  return self;
}
- (NSUInteger)count {
  return _set.count;
}
- (id)member:(id)object {
  return [_set member:object];
}
- (void)addObject:(id)object {
  if ([_set member:object]) return;
  [_set addObject:object];
  [_items addObject:object];
}
- (void)removeObject:(id)object {
  id item = [_set member:object];
  if (!item) return;
  [_items removeObjectIdenticalTo:item];
  [_set removeObject:item];
}
- (NSEnumerator *)objectEnumerator {
  return inOrder(_items).objectEnumerator;
}
- (id)copyWithZone:(NSZone *)zone {
  return self;
}
- (id)mutableCopyWithZone:(NSZone *)zone {
  return [[ListedUnion alloc] initWithArray:_items];
}
@end

// A set expression makes its set of a list with this.
@implementation NSMutableSet (Listed)
+ (instancetype)setWithArray:(NSArray *)items {
  return [[(listed && self == NSMutableSet.class ? ListedUnion.class : self) alloc] initWithArray:items];
}
@end

// A Listed is a set that gives its items in the order that it got them in. NSPredicate answers some questions by the order of a set, which is that of its hash table. With one of these it has the library's.
@interface Listed : NSSet
@end

@implementation Listed {
  NSArray *_items;
  NSSet *_set;
}
- (instancetype)initWithObjects:(const id[])objects count:(NSUInteger)count {
  if ((self = [super init])) {
    _set = [NSSet setWithObjects:objects count:count];
    NSMutableArray *items = [NSMutableArray array];
    for (NSUInteger i = 0; i < count; i++)
      if ([_set member:objects[i]] == objects[i] && ![items containsObject:objects[i]]) [items addObject:objects[i]];
    _items = items;
  }
  return self;
}
- (NSUInteger)count {
  return _items.count;
}
- (id)member:(id)object {
  return [_set member:object];
}
- (NSEnumerator *)objectEnumerator {
  return _items.objectEnumerator;
}
- (id)copyWithZone:(NSZone *)zone {
  return self;
}
- (id)mutableCopyWithZone:(NSZone *)zone {
  return [[ListedUnion alloc] initWithArray:_items];
}
// The values of a key are in the library's order too.
- (id)valueForKey:(NSString *)key {
  return again([super valueForKey:key]);
}
- (id)valueForKeyPath:(NSString *)path {
  return again([super valueForKeyPath:path]);
}
static id again(id values) {
  return [values isKindOfClass:NSSet.class] ? [[Listed alloc] initWithArray:inOrder([values allObjects])] : values;
}
@end

// value is an object for a value in the wire encoding, with NSNull for nil. *lost becomes YES where NSDate can't hold a date.
static id value(id wire) {
  if ([wire isKindOfClass:NSArray.class]) {
    NSMutableArray *a = [NSMutableArray array];
    for (id x in wire) [a addObject:value(x)];
    return [a copy];
  }
  if (![wire isKindOfClass:NSDictionary.class]) return wire;
  NSString *tag = [wire allKeys].firstObject;
  id v = wire[tag];
  if ([tag isEqual:@"real"]) return @(strtod([v UTF8String], NULL));
  if ([tag isEqual:@"data"]) return [[NSData alloc] initWithBase64EncodedString:v options:0];
  if ([tag isEqual:@"opaque"]) {
    Given *g = v[@"order"] ? [OrderedGiven new] : [Given new];
    g.wire = v;
    return g;
  }
  if ([tag isEqual:@"date"]) {
    NSDateFormatter *f = [NSDateFormatter new];
    f.locale = [NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
    f.timeZone = [NSTimeZone timeZoneForSecondsFromGMT:0];
    f.dateFormat = @"yyyy-MM-dd'T'HH:mm:ss";
    // RFC 3339 has the Gregorian calendar for all dates, where Foundation goes over to the Julian one before 1582-10-15
    f.gregorianStartDate = [NSDate dateWithTimeIntervalSinceReferenceDate:-1e12];
    NSString *fraction = [v length] > 20 ? [v substringWithRange:NSMakeRange(19, [v length] - 20)] : @"0";
    return [[f dateFromString:[v substringToIndex:19]] dateByAddingTimeInterval:fraction.doubleValue];
  }
  if ([tag isEqual:@"set"]) return listed ? [[Listed alloc] initWithArray:value(v)] : [NSSet setWithArray:value(v)];
  NSMutableDictionary *d = [NSMutableDictionary dictionary];
  for (NSString *k in v) d[k] = value(v[k]);
  return [d copy];
}

static NSArray *arguments(NSArray *wire) {
  NSMutableArray *a = [NSMutableArray array];
  for (NSDictionary *x in wire) [a addObject:x[@"keypath"] ?: value(x[@"value"])];
  return a;
}

static NSPredicate *parse(NSDictionary *question, NSString **why) {
  @try {
    return [NSPredicate predicateWithFormat:question[@"format"] argumentArray:arguments(question[@"arguments"])];
  } @catch (id e) {
    *why = [e isKindOfClass:NSException.class] ? [e reason] : [e description];
    return nil;
  }
}

// made is the NSPredicate or NSExpression of each node of a view, the last of which is the whole. It raises where one of NSPredicate's constructors does.
static id made(NSDictionary *view) {
  NSMutableArray *all = [NSMutableArray array];
  for (NSDictionary *node in view[@"nodes"]) {
    NSString *kind = node.allKeys.firstObject;
    NSDictionary *f = node[kind];
    id (^at)(NSString *) = ^id(NSString *name) {
      return all[[f[name] unsignedIntegerValue]];
    };
    NSArray * (^each)(NSString *) = ^(NSString *name) {
      NSMutableArray *a = [NSMutableArray array];
      for (NSNumber *i in f[name]) [a addObject:all[i.unsignedIntegerValue]];
      return a;
    };
    id one = nil;
    if ([kind isEqual:@"comparison"]) {
      one = [NSComparisonPredicate predicateWithLeftExpression:at(@"left_expression") rightExpression:at(@"right_expression") modifier:[f[@"comparison_predicate_modifier"] unsignedIntegerValue] type:[f[@"predicate_operator_type"] unsignedIntegerValue] options:[f[@"options"] unsignedIntegerValue]];
    } else if ([kind isEqual:@"compound"]) {
      one = [[NSCompoundPredicate alloc] initWithType:[f[@"compound_predicate_type"] unsignedIntegerValue] subpredicates:each(@"subpredicates")];
    } else if ([kind isEqual:@"constant"]) {
      one = [NSPredicate predicateWithValue:[f[@"value"] boolValue]];
    } else if ([kind isEqual:@"constant_value"]) {
      id v = value(f[@"constant_value"]);
      one = [NSExpression expressionForConstantValue:v == NSNull.null ? nil : v];
    } else if ([kind isEqual:@"evaluated_object"]) {
      one = [NSExpression expressionForEvaluatedObject];
    } else if ([kind isEqual:@"variable"]) {
      one = [NSExpression expressionForVariable:f[@"variable"]];
    } else if ([kind isEqual:@"key_path"]) {
      one = [NSExpression expressionForKeyPath:f[@"key_path"]];
    } else if ([kind isEqual:@"aggregate"]) {
      one = [NSExpression expressionForAggregate:each(@"collection")];
    } else if ([kind isEqual:@"subquery"]) {
      one = [NSExpression expressionForSubquery:at(@"collection") usingIteratorVariable:f[@"variable"] predicate:at(@"predicate")];
    } else if ([kind isEqual:@"union_set"]) {
      one = [NSExpression expressionForUnionSet:at(@"left_expression") with:at(@"right_expression")];
    } else if ([kind isEqual:@"intersect_set"]) {
      one = [NSExpression expressionForIntersectSet:at(@"left_expression") with:at(@"right_expression")];
    } else if ([kind isEqual:@"minus_set"]) {
      one = [NSExpression expressionForMinusSet:at(@"left_expression") with:at(@"right_expression")];
    } else if ([kind isEqual:@"any_key"]) {
      one = [NSExpression expressionForAnyKey];
    } else if ([kind isEqual:@"conditional"]) {
      one = [NSExpression expressionForConditional:at(@"predicate") trueExpression:at(@"true_expression") falseExpression:at(@"false_expression")];
    } else if ([kind isEqual:@"function"] && f[@"operand"] == NSNull.null) {
      one = [NSExpression expressionForFunction:f[@"function"] arguments:each(@"arguments")];
    } else if ([kind isEqual:@"function"]) {
      one = [NSExpression expressionForFunction:at(@"operand") selectorName:f[@"function"] arguments:each(@"arguments")];
    } else {
      fprintf(stderr, "compare: NSPredicate has no constructor for %s\n", kind.UTF8String);
      exit(2);
    }
    [all addObject:one];
  }
  return all.lastObject;
}

// predicate is the one of a request, or nil with the reason why there is none.
static NSPredicate *predicate(NSDictionary *request, NSString **why) {
  if (!request[@"view"]) return parse(request, why);
  @try {
    return made(request[@"view"]);
  } @catch (id e) {
    *why = [e isKindOfClass:NSException.class] ? [e reason] : [e description];
    return nil;
  }
}

// evaluated is what NSPredicate answers, true, false or raises.
static NSString *evaluated(NSPredicate *p, NSDictionary *request, NSString **why) {
  id object = value(request[@"object"]);
  if (object == NSNull.null) object = nil;
  NSMutableDictionary *variables = [NSMutableDictionary dictionary];
  if ([request[@"variables"] isKindOfClass:NSDictionary.class])
    for (NSString *k in request[@"variables"]) variables[k] = value(request[@"variables"][k]);
  @try {
    return [p evaluateWithObject:object substitutionVariables:variables] ? @"true" : @"false";
  } @catch (id e) {
    *why = ([e isKindOfClass:NSException.class] ? [e reason] : [e description]) ?: @"no reason";
    return @"raises";
  }
}

// written is a value as text, where one of another kind is another text, and so is another number however close. An integer that only an unsigned one can hold is a real, as the wire encoding has it.
static NSString *written(id v) {
  if (v == nil) return @"nil";
  if (v == NSNull.null) return @"NSNull";
  if ([v isKindOfClass:Given.class]) return [NSString stringWithFormat:@"%@ %@ %@", [v wire][@"name"], [v wire][@"id"], [v wire][@"instance"] ?: @""];
  if ([v isKindOfClass:NSNumber.class]) {
    if (CFGetTypeID((__bridge CFTypeRef)v) == CFBooleanGetTypeID()) return [v boolValue] ? @"true" : @"false";
    BOOL large = [v compare:@(LLONG_MAX)] == NSOrderedDescending;
    return large || CFNumberIsFloatType((__bridge CFNumberRef)v) ? [NSString stringWithFormat:@"real %.17g", [v doubleValue]] : [NSString stringWithFormat:@"%lld", [v longLongValue]];
  }
  if ([v isKindOfClass:NSString.class]) return [NSString stringWithFormat:@"\"%@\"", v];
  if ([v isKindOfClass:NSDate.class]) return [NSString stringWithFormat:@"date %.17g", [v timeIntervalSinceReferenceDate]];
  if ([v isKindOfClass:NSData.class]) return [NSString stringWithFormat:@"data %@", [v base64EncodedStringWithOptions:0]];
  NSMutableArray *parts = [NSMutableArray array];
  if ([v isKindOfClass:NSDictionary.class]) {
    for (NSString *k in [[v allKeys] sortedArrayUsingSelector:@selector(compare:)]) [parts addObject:[NSString stringWithFormat:@"%@: %@", written(k), written(v[k])]];
    return [NSString stringWithFormat:@"{%@}", [parts componentsJoinedByString:@", "]];
  }
  if ([v isKindOfClass:NSArray.class]) {
    for (id x in v) [parts addObject:written(x)];
    return [NSString stringWithFormat:@"[%@]", [parts componentsJoinedByString:@", "]];
  }
  if ([v isKindOfClass:NSSet.class]) {
    for (id x in v) [parts addObject:written(x)];
    return [NSString stringWithFormat:@"set {%@}", [[parts sortedArrayUsingSelector:@selector(compare:)] componentsJoinedByString:@", "]];
  }
  return [NSString stringWithFormat:@"a %@", [v class]];
}

// appleValue is the value NSExpression gives an expression.
static NSDictionary *appleValue(NSDictionary *request) {
  NSExpression *e = nil;
  @try {
    e = [NSExpression expressionWithFormat:request[@"expression"] argumentArray:arguments(request[@"arguments"])];
  } @catch (id x) {
    return @{@"apple" : @"doesn't parse", @"apple why" : ([x isKindOfClass:NSException.class] ? [x reason] : [x description]) ?: @"no reason"};
  }
  id object = value(request[@"object"]);
  NSMutableDictionary *variables = [NSMutableDictionary dictionary];
  if ([request[@"variables"] isKindOfClass:NSDictionary.class])
    for (NSString *k in request[@"variables"]) variables[k] = value(request[@"variables"][k]);
  @try {
    return @{@"apple" : written([e expressionValueWithObject:object == NSNull.null ? nil : object context:variables])};
  } @catch (id x) {
    return @{@"apple" : @"raises", @"apple why" : ([x isKindOfClass:NSException.class] ? [x reason] : [x description]) ?: @"no reason"};
  }
}

// best is the shortest of a few runs, since the first one pays for what later ones find ready.
static double best(void (^run)(void)) {
  uint64_t least = UINT64_MAX;
  for (int i = 0; i < 5; i++) {
    uint64_t start = mach_absolute_time();
    @autoreleasepool {
      run();
    }
    uint64_t took = mach_absolute_time() - start;
    if (took < least) least = took;
  }
  return microseconds(least);
}

// ours is the library's outcome, with its code for one that isn't a result.
static NSString *ours(NSDictionary *answer, NSString **why) {
  if (answer[@"value"] == NSNull.null) return written(answer[@"null"] ? NSNull.null : nil);
  if (answer[@"value"]) return written(value(answer[@"value"]));
  if (answer[@"result"]) return [answer[@"result"] boolValue] ? @"true" : @"false";
  NSString *code = answer[@"error"][@"code"], *phase = answer[@"error"][@"phase"];
  *why = [NSString stringWithFormat:@"%@: %@", code, answer[@"error"][@"message"]];
  if ([phase isEqual:@"request"]) return @"can't be made";
  if ([phase isEqual:@"parse"] || [code isEqual:@"release-doesnt-parse"]) return @"doesn't parse";
  if ([code isEqual:@"release-crashes"]) return @"ends the process";
  if ([phase isEqual:@"evaluate"]) return @"raises";
  return [NSString stringWithFormat:@"fails with %@", code];
}

static NSDictionary *answer(NSDictionary *request, NSString *release) {
  NSMutableDictionary *out = [NSMutableDictionary dictionary];
  NSString *why = nil;
  if (request[@"only_text"]) return @{@"ours" : @"has a text"};
  if (request[@"expression"]) {
    NSDictionary *made = call("expression", @{@"format" : request[@"expression"], @"arguments" : request[@"arguments"] ?: @[], @"release" : release});
    NSDictionary *asked = made[@"view"] ? @{@"view" : made[@"view"], @"object" : request[@"object"], @"variables" : request[@"variables"] ?: @{}, @"now" : request[@"now"], @"release" : release} : nil;
    out[@"ours"] = ours(asked ? call("expression_value", asked) : made, &why);
  } else if (request[@"view"]) {
    NSDictionary *compiled = call("compile_view", @{@"view" : request[@"view"], @"release" : release});
    if (compiled[@"compiled"]) {
      NSMutableDictionary *asked = [@{@"compiled" : compiled[@"compiled"], @"now" : request[@"now"]} mutableCopy];
      for (NSString *k in @[ @"object", @"variables" ])
        if (request[k] && request[k] != NSNull.null) asked[k] = request[k];
      out[@"ours"] = ours(call("evaluate", asked), &why);
      NSDictionary *other = request[@"other"] ? call("compile_view", @{@"view" : request[@"other"], @"release" : release}) : request[@"other_format"] ? call("compile", @{@"format" : request[@"other_format"], @"release" : release}) : nil;
      NSDictionary *equal = other[@"compiled"] ? call("is_equal", @{@"a" : compiled[@"compiled"], @"b" : other[@"compiled"]}) : nil;
      if (equal[@"result"]) out[@"ours equal"] = [equal[@"result"] boolValue] ? @"equal" : @"not equal";
    } else {
      out[@"ours"] = ours(compiled, &why);
    }
  } else {
    NSMutableDictionary *asked = [request mutableCopy];
    asked[@"release"] = release;
    [asked removeObjectForKey:@"large"];
    NSData *d = [NSJSONSerialization dataWithJSONObject:asked options:0 error:NULL];
    size_t length = 0;
    uint8_t *a = moof_evaluate_json(d.bytes, d.length, &length);
    out[@"ours"] = ours([NSJSONSerialization JSONObjectWithData:[text(a, length) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL], &why);
    NSDictionary *compiled = request[@"large"] ? call("compile", @{@"format" : request[@"format"], @"arguments" : request[@"arguments"], @"release" : release}) : nil;
    if (compiled[@"compiled"]) {
      // one by one, and all in one call
      NSArray *objects = @[ request[@"object"], request[@"large"], request[@"object"] ];
      NSMutableDictionary *many = [@{@"compiled" : compiled[@"compiled"], @"variables" : request[@"variables"], @"now" : request[@"now"], @"objects" : objects} mutableCopy];
      NSArray *results = call("evaluate_many", many)[@"results"];
      [many removeObjectForKey:@"objects"];
      NSMutableArray *each = [NSMutableArray array];
      for (NSUInteger i = 0; i < 3; i++) {
        many[@"object"] = objects[i];
        NSString *one = ours(call("evaluate", many), &why), *other = nil;
        BOOL same = [ours(results[i], &other) isEqual:one] && (i == 1 || [one isEqual:out[@"ours"]]);
        [each addObject:same ? one : @"another answer for another call"];
      }
      out[@"ours"] = [each componentsJoinedByString:@", "];
    }
  }
  if (why) out[@"ours why"] = why;
  return out;
}

static void put(NSDictionary *line) {
  NSMutableData *d = [[NSJSONSerialization dataWithJSONObject:line options:0 error:NULL] mutableCopy];
  [d appendBytes:"\n" length:1];
  write(STDOUT_FILENO, d.bytes, d.length);
}

// reread is the text of what a side makes of a text, or nil where the library says that its own is different.
static NSString *reread(NSString *format, NSString *release) {
  NSDictionary *compiled = call("compile", @{@"format" : format, @"release" : release});
  if (!compiled[@"compiled"]) return [NSString stringWithFormat:@"(doesn't parse) %@", compiled[@"error"][@"code"]];
  NSDictionary *text = call("predicate_format", @{@"compiled" : compiled[@"compiled"]});
  for (NSDictionary *w in text[@"warnings"])
    if ([w[@"code"] isEqual:@"text-differs"]) return nil;
  return text[@"format"];
}

static NSString *appleReread(NSString *format) {
  NSString *why = nil;
  return parse(@{@"format" : format}, &why).predicateFormat ?: @"(doesn't parse)";
}

// texts adds what each side has as the text of a question, and as the text of NSPredicate's text read again. An expression's is read again as one side of a comparison.
static void texts(NSMutableDictionary *out, NSDictionary *request, NSPredicate *p, NSString *release) {
  NSArray *args = request[@"arguments"] ?: @[];
  NSString *theirs = nil;
  @try {
    theirs = request[@"expression"] ? [NSExpression expressionWithFormat:request[@"expression"] argumentArray:arguments(args)].description : p.predicateFormat;
  } @catch (id e) {
    // an operator without its arguments, as in multiply:by:()
    return;
  }
  NSDictionary *asked = nil;
  if (request[@"expression"]) {
    asked = call("expression", @{@"format" : request[@"expression"], @"arguments" : args, @"release" : release});
    // what the view alone doesn't show
    if (asked[@"text_warnings"]) out[@"differs"] = @YES;
    asked = asked[@"view"] ? @{@"view" : asked[@"view"], @"release" : release} : nil;
  } else if (request[@"view"]) {
    asked = @{@"view" : request[@"view"], @"release" : release};
  } else {
    asked = call("compile", @{@"format" : request[@"format"], @"arguments" : args, @"release" : release});
    asked = asked[@"compiled"] ? @{@"compiled" : asked[@"compiled"]} : nil;
  }
  if (!theirs || !asked) return;
  NSDictionary *ours = call("predicate_format", asked);
  out[@"apple text"] = theirs;
  out[@"ours text"] = ours[@"format"] ?: [NSString stringWithFormat:@"(no text) %@", ours[@"error"][@"code"]];
  for (NSDictionary *w in ours[@"warnings"])
    if ([w[@"message"] hasSuffix:@"the items of a set"]) out[@"set order"] = @YES;
    else out[[w[@"code"] isEqual:@"text-differs"] ? @"differs" : @"unconfirmed"] = @YES;
  put(out);
  NSString *format = request[@"expression"] ? [theirs stringByAppendingString:@" == 1"] : theirs;
  out[@"apple text again"] = appleReread(format);
  out[@"ours text again"] = reread(format, release);
}

static NSDictionary *apple(NSDictionary *request, NSPredicate **parsed) {
  NSString *why = nil;
  if (request[@"expression"]) return appleValue(request);
  NSPredicate *p = predicate(request, &why);
  *parsed = p;
  if (!p) return @{@"apple" : request[@"view"] ? @"can't be made" : @"doesn't parse", @"apple why" : why ?: @"no reason"};
  if (request[@"only_text"]) return @{@"apple" : @"has a text"};
  NSString *answer = evaluated(p, request, &why);
  if (request[@"large"]) answer = [@[ answer, evaluated(p, @{@"object" : request[@"large"], @"variables" : request[@"variables"]}, &why), evaluated(p, request, &why) ] componentsJoinedByString:@", "];
  return why ? @{@"apple" : answer, @"apple why" : why} : @{@"apple" : answer};
}

// timed adds how long creating and evaluating take on each side, in microseconds. The library compiles without its cache, which would only look a repeated format up.
static void timed(NSMutableDictionary *out, NSDictionary *request, NSPredicate *p, NSString *release) {
  id object = value(request[@"object"]);
  if (object == NSNull.null) object = nil;
  NSMutableDictionary *variables = [NSMutableDictionary dictionary];
  for (NSString *k in request[@"variables"]) variables[k] = value(request[@"variables"][k]);
  NSArray *args = arguments(request[@"arguments"]);
  NSString *format = request[@"format"];
  NSMutableDictionary *asked = [request mutableCopy];
  asked[@"release"] = release;
  NSData *d = [NSJSONSerialization dataWithJSONObject:asked options:0 error:NULL];
  out[@"apple once"] = @(best(^{
    [[NSPredicate predicateWithFormat:format argumentArray:args] evaluateWithObject:object substitutionVariables:variables];
  }));
  out[@"apple again"] = @(best(^{
    [p evaluateWithObject:object substitutionVariables:variables];
  }));
  out[@"ours once"] = @(best(^{
    size_t length;
    uint8_t *a = moof_evaluate_json(d.bytes, d.length, &length);
    moof_free(a, length);
  }));
}

// A worker that dies by a signal exits instead, so that macOS doesn't write a crash report for each.
static void died(int sig) {
  _exit(sig == SIGALRM ? 98 : 99);
}

static int work(NSArray<NSDictionary *> *questions, NSString *release, NSUInteger first, NSUInteger last) {
  for (int s = 1; s < 32; s++) {
    if (s == SIGSEGV || s == SIGBUS || s == SIGILL || s == SIGFPE || s == SIGABRT || s == SIGTRAP || s == SIGALRM) signal(s, died);
  }
  for (NSUInteger i = first; i < last; i++) {
    @autoreleasepool {
      NSDictionary *request = questions[i][@"asked"];
      NSMutableDictionary *out = [answer(request, release) mutableCopy];
      out[@"i"] = @(i);
      // the library's answer goes first, for the parent to have when NSPredicate ends the process
      put(out);
      alarm(kSeconds);
      NSPredicate *p = nil;
      NSDate *asked = [NSDate date];
      [out addEntriesFromDictionary:apple(request, &p)];
      if (![out[@"apple"] isEqual:out[@"ours"]] && [request.description containsString:@"set"]) {
        listed = YES;
        NSPredicate *again = nil;
        NSDictionary *other = apple(request, &again);
        listed = NO;
        if ([other[@"apple"] isEqual:out[@"ours"]]) out[@"by order"] = @YES;
      }
      // timing asks many times over, too often for a pattern that NSPredicate gives up after half a second
      double seconds = -asked.timeIntervalSinceNow;
      BOOL quick = seconds < 0.01;
      // that is an answer of false, whatever a longer search would have found. NSPredicate counts steps, and a fast Mac is done with them in a quarter of a second.
      if (seconds > 0.2 && [out[@"apple"] isEqual:@"false"]) out[@"gave up"] = @YES;
      put(out);
      if (![out[@"apple"] isEqual:@"doesn't parse"]) texts(out, request, p, release);
      BOOL built = request[@"view"] != nil;
      if (p && (request[@"other"] || request[@"other_format"])) {
        NSString *why = nil;
        NSPredicate *q = predicate(request[@"other"] ? @{@"view" : request[@"other"]} : @{@"format" : request[@"other_format"]}, &why);
        if (q) out[@"apple equal"] = [p isEqual:q] ? @"equal" : @"not equal";
      }
      NSDictionary *compiled = !p || request[@"only_text"] ? nil : built ? call("compile_view", @{@"view" : request[@"view"], @"release" : release}) : call("compile", @{@"format" : request[@"format"], @"arguments" : request[@"arguments"] ?: @[], @"release" : release});
      if (compiled[@"compiled"]) {
        NSDictionary *encoding = [NSJSONSerialization JSONObjectWithData:[compiled[@"compiled"] dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
        NSDictionary *canonical = encoding[@"derived"][@"canonical"];
        NSString *why = nil;
        NSPredicate *q = parse(canonical, &why);
        out[@"canonical"] = canonical[@"format"];
        BOOL same = q && (built ? [evaluated(q, request, &why) isEqual:out[@"apple"]] : [p isEqual:q]);
        out[@"canonical is"] = !q ? @"not parsed" : same ? @"equal" : @"different";
        if (!q) out[@"canonical why"] = why;
        // whether a format that is the same but for its grouping is equal, for both
        NSDictionary *again = built && q ? call("compile_canonical", @{@"format" : canonical[@"format"], @"arguments" : canonical[@"arguments"], @"release" : release}) : nil;
        NSDictionary *equal = again[@"compiled"] ? call("is_equal", @{@"a" : compiled[@"compiled"], @"b" : again[@"compiled"]}) : nil;
        if (equal[@"result"] && [equal[@"result"] boolValue] != [p isEqual:q]) {
          out[@"canonical is"] = [equal[@"result"] boolValue] ? @"equal here, and not" : @"not equal here, and is";
        }
      }
      if (p && !built && quick && [out[@"apple"] isEqual:out[@"ours"]] && ([out[@"apple"] isEqual:@"true"] || [out[@"apple"] isEqual:@"false"])) timed(out, request, p, release);
      alarm(0);
      out[@"done"] = @YES;
      put(out);
    }
  }
  return 0;
}

// answers runs workers until each question has its answers.
static NSArray<NSMutableDictionary *> *answers(NSString *program, NSString *file, NSString *release, NSUInteger first, NSUInteger last) {
  NSMutableArray *out = [NSMutableArray array];
  while (first < last) {
    NSTask *t = [NSTask new];
    t.executableURL = [NSURL fileURLWithPath:program];
    t.arguments = @[ file, release, @"worker", @(first).stringValue, @(last).stringValue ];
    NSPipe *pipe = [NSPipe pipe];
    t.standardOutput = pipe;
    // NSPredicate logs what it refuses, and the exceptions are reported here
    t.standardError = NSFileHandle.fileHandleWithNullDevice;
    [t launchAndReturnError:NULL];
    NSData *d = [pipe.fileHandleForReading readDataToEndOfFile];
    [t waitUntilExit];
    NSMutableDictionary *latest = nil;
    for (NSString *l in [[[NSString alloc] initWithData:d encoding:NSUTF8StringEncoding] componentsSeparatedByString:@"\n"]) {
      if (l.length == 0) continue;
      NSMutableDictionary *a = [NSJSONSerialization JSONObjectWithData:[l dataUsingEncoding:NSUTF8StringEncoding] options:NSJSONReadingMutableContainers error:NULL];
      if (latest && [latest[@"i"] isEqual:a[@"i"]]) [out removeLastObject];
      latest = a;
      [out addObject:a];
    }
    if (t.terminationStatus == 0) break;
    if (!latest || latest[@"done"]) {
      fprintf(stderr, "compare: a worker ended with %d before it had an answer\n", t.terminationStatus);
      exit(2);
    }
    NSString *how = t.terminationStatus == 98 ? [NSString stringWithFormat:@"no answer in %u seconds", kSeconds] : @"the process died";
    if (latest[@"apple text"] && !latest[@"apple text again"]) {
      latest[@"apple text again"] = @"(doesn't parse)";
    } else if (latest[@"apple"]) {
      latest[@"canonical is"] = @"the end of the process";
      latest[@"canonical why"] = how;
    } else {
      latest[@"apple"] = @"ends the process";
      latest[@"apple why"] = how;
    }
    first = [latest[@"i"] unsignedIntegerValue] + 1;
  }
  return out;
}

static NSString *median(NSArray<NSDictionary *> *all, NSString *name) {
  NSMutableArray *v = [NSMutableArray array];
  for (NSDictionary *a in all)
    if (a[name]) [v addObject:a[name]];
  [v sortUsingSelector:@selector(compare:)];
  return v.count ? [NSString stringWithFormat:@"%.1f", [v[v.count / 2] doubleValue]] : @"-";
}

// letters is how often each character is in a text.
static NSCountedSet *letters(NSString *s) {
  NSCountedSet *all = [NSCountedSet set];
  for (NSUInteger i = 0; i < s.length; i++) [all addObject:@([s characterAtIndex:i])];
  return all;
}

/*
textDiffers is what is different about the text of a question, or nil. These aren't compared:
- the order of the items of a set in a text, but what they are is;
- a text that the library says is unconfirmed. One that it says is different has to be;
- a text read again that the library says is different, as one with FIRST or a whole number past 64 bits is;
- a text read again that either side doesn't parse, such as ~0, or has no answer for. What the library doesn't read is asked about as a question of its own.
*/
static NSString *textDiffers(NSDictionary *a) {
  if (!a[@"apple text"] || [a[@"unconfirmed"] boolValue]) return nil;
  if (a[@"set order"] && !a[@"differs"]) return [letters(a[@"apple text"]) isEqual:letters(a[@"ours text"])] ? nil : @"The text is another one, not just by the order of a set";
  if ([a[@"differs"] boolValue]) return [a[@"apple text"] isEqual:a[@"ours text"]] ? @"The text is the same, and has a warning that it isn't" : nil;
  if (![a[@"apple text"] isEqual:a[@"ours text"]]) return @"The text is another one";
  NSString *again = a[@"apple text again"], *ours = a[@"ours text again"];
  if (again && ours && ![again isEqual:ours] && ![again hasPrefix:@"(doesn't parse)"] && ![ours hasPrefix:@"(doesn't parse)"]) return @"The text reads back otherwise";
  return nil;
}

// cut is a text on one line, short enough to read.
static NSString *cut(NSString *s) {
  s = [s stringByReplacingOccurrencesOfString:@"\n" withString:@" "];
  return s.length > 300 ? [[s substringToIndex:300] stringByAppendingString:@"..."] : s;
}

// title is the format of a question, or the nearest one for a predicate that isn't of a format.
static NSString *title(NSDictionary *q) {
  if (q[@"asked"][@"only_text"]) return @"";
  for (NSString *k in @[ @"format", @"expression" ])
    if (q[@"asked"][k]) return q[@"asked"][k];
  return [q[@"shown"] isKindOfClass:NSString.class] ? q[@"shown"] : @"(can't be made here)";
}

/*
measure prints how long NSPredicate and this library take for the same predicates: those with a name each for itself, and the others together.

A Mac that is busy with other things slows everything down, but both sides about the same if they are asked right after each other. So they take turns with batches of about kBatch microseconds, and each turn gives one ratio. What is printed is the median of the times and of the ratios, and between which two values the middle half of the ratios is.

What the clock is running for:
- make: predicateWithFormat:argumentArray:, and the call "compile", which also writes the predicate as text to be stored.
- evaluate: evaluateWithObject: on an NSPredicate and an object that are there already, and the call "evaluate" with the id of a predicate that is there already. The library is given the object as JSON and reads it each time, which is a part of its time. Writing that JSON isn't.
- both: making a predicate and evaluating it once, and moof_evaluate_json, which does that in one call.
- 10,000 objects: evaluate for each of that many objects, all in their own memory, and the call "evaluate_many" with all of them.
Freeing what a call makes counts too, on both sides.
*/
static const double kBatch = 50;
static const int kObjects = 10000;

typedef void (^Run)(void);

typedef struct {
  double theirs, ours, ratio, low, high;
} Pair;

static int ascending(const void *a, const void *b) {
  double x = *(const double *)a, y = *(const double *)b;
  return (x > y) - (x < y);
}

static double at(double *sorted, int n, double part) {
  return sorted[(int)((n - 1) * part + 0.5)];
}

// took is the microseconds of one call of run, over that many.
static double took(Run run, int calls) {
  uint64_t start = mach_absolute_time();
  @autoreleasepool {
    for (int i = 0; i < calls; i++) run();
  }
  return microseconds(mach_absolute_time() - start) / calls;
}

// calls is how many calls of run make a batch.
static int calls(Run run) {
  if (took(run, 1) > 20 * kBatch) return 1;
  took(run, 3);
  double least = INFINITY;
  for (int i = 0; i < 10; i++) least = MIN(least, took(run, 1));
  return MAX(1, (int)(kBatch / MAX(least, 0.05)));
}

static Pair compared(Run theirs, Run ours, int turns) {
  double *t = malloc(turns * sizeof *t), *o = malloc(turns * sizeof *o), *r = malloc(turns * sizeof *r);
  int m = calls(theirs), n = calls(ours);
  for (int i = 0; i < turns; i++) {
    if (i % 2 == 0) t[i] = took(theirs, m);
    o[i] = took(ours, n);
    if (i % 2 == 1) t[i] = took(theirs, m);
    r[i] = o[i] / t[i];
  }
  qsort(t, turns, sizeof *t, ascending);
  qsort(o, turns, sizeof *o, ascending);
  qsort(r, turns, sizeof *r, ascending);
  Pair p = {at(t, turns, 0.5), at(o, turns, 0.5), at(r, turns, 0.5), at(r, turns, 0.25), at(r, turns, 0.75)};
  free(t);
  free(o);
  free(r);
  return p;
}

static void row(const char *name, const char *what, Pair p) {
  printf("%-18s %-22s %10.2f %10.2f %7.2f   %.2f to %.2f\n", name, what, p.theirs, p.ours, p.ratio, p.low, p.high);
}

static NSData *json(NSDictionary *request) {
  return [NSJSONSerialization dataWithJSONObject:request options:0 error:NULL];
}

// asking is a call of the library whose answer is thrown away.
static Run asking(const char *op, NSData *request) {
  const uint8_t *bytes = request.bytes;
  size_t size = request.length, name = strlen(op);
  return ^{
    size_t length;
    // the block keeps the request
    (void)request;
    moof_free(moof_call_json((const uint8_t *)op, name, bytes, size, &length), length);
  };
}

static Run evaluating(NSPredicate *p, id object, NSDictionary *variables) {
  if (variables.count == 0) return ^{
    [p evaluateWithObject:object];
  };
  return ^{
    [p evaluateWithObject:object substitutionVariables:variables];
  };
}

// many measures kObjects copies of an object, in milliseconds.
static void many(const char *name, NSPredicate *p, NSDictionary *compiled, id wire) {
  NSMutableArray *objects = [NSMutableArray array], *requests = [NSMutableArray array], *wires = [NSMutableArray array];
  for (int i = 0; i < kObjects; i++) {
    [objects addObject:value(wire)];
    [requests addObject:json(@{@"compiled" : compiled, @"object" : wire})];
    [wires addObject:wire];
  }
  Run theirs = ^{
    for (id o in objects) @autoreleasepool {
        [p evaluateWithObject:o];
      }
  };
  Run each = ^{
    for (NSData *d in requests) asking("evaluate", d)();
  };
  Run batch = asking("evaluate_many", json(@{@"compiled" : compiled, @"objects" : wires}));
  Pair one = compared(theirs, each, 7), all = compared(theirs, batch, 7);
  one.theirs /= 1000, one.ours /= 1000, all.theirs /= 1000, all.ours /= 1000;
  row(name, "10,000 objects, ms", one);
  row("", "the same in a batch, ms", all);
}

static int measure(NSArray<NSDictionary *> *questions, NSString *release) {
  // on the fast cores, and before what runs in the background
  pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
  char chip[128] = "";
  size_t size = sizeof chip;
  sysctlbyname("machdep.cpu.brand_string", chip, &size, NULL, 0);
  double load = 0;
  getloadavg(&load, 1);
  printf("%s, macOS %s, the library as %s, a load of %.0f. Times are medians in microseconds.\n\n", chip, NSProcessInfo.processInfo.operatingSystemVersionString.UTF8String, release.UTF8String, load);
  printf("%-18s %-22s %10s %10s %7s   %s\n", "", "", "Apple", "ours", "ratio", "middle half of the ratios");
  const char *names[] = {"make (compile)", "evaluate", "both (evaluate_json)"};
  NSMutableArray<NSArray *> *others = [NSMutableArray array];
  NSUInteger left = 0;
  for (NSDictionary *q in questions) @autoreleasepool {
      NSDictionary *request = q[@"asked"];
      NSString *format = request[@"format"], *why = nil;
      NSArray *args = arguments(request[@"arguments"]);
      NSPredicate *p = parse(request, &why);
      id object = value(request[@"object"]);
      if (object == NSNull.null) object = nil;
      NSMutableDictionary *variables = [NSMutableDictionary dictionary];
      for (NSString *k in request[@"variables"]) variables[k] = value(request[@"variables"][k]);

      NSMutableDictionary *make = [@{@"format" : format, @"release" : release} mutableCopy], *evaluate = [NSMutableDictionary dictionary], *both = [request mutableCopy];
      if (args.count) make[@"arguments"] = request[@"arguments"];
      NSDictionary *made = call("compile", make);
      if (made[@"derived"]) evaluate[@"compiled"] = @{@"id" : made[@"derived"][@"id"]};
      for (NSString *k in @[ @"object", @"variables" ]) evaluate[k] = request[k];
      both[@"release"] = release;

      // both have to give the same answer, and soon: a pattern that NSPredicate gives up on takes half a second
      NSDate *start = [NSDate date];
      NSString *theirs = p ? evaluated(p, request, &why) : @"doesn't parse", *mine = ours(made[@"derived"] ? call("evaluate", evaluate) : made, &why);
      if (![theirs isEqual:mine] || ![@[ @"true", @"false" ] containsObject:theirs] || -start.timeIntervalSinceNow > 0.1) {
        left++;
        continue;
      }
      NSData *whole = json(both);
      Run apple = evaluating(p, object, variables);
      int turns = q[@"named"] ? 1500 : 150;
      Pair pairs[] = {
          compared(
              ^{
                [NSPredicate predicateWithFormat:format argumentArray:args];
              },
              asking("compile", json(make)), turns),
          compared(apple, asking("evaluate", json(evaluate)), turns),
          compared(
              ^{
                evaluating([NSPredicate predicateWithFormat:format argumentArray:args], object, variables)();
              },
              ^{
                size_t length;
                moof_free(moof_evaluate_json(whole.bytes, whole.length, &length), length);
              },
              turns),
      };
      if (!q[@"named"]) {
        NSMutableArray *one = [NSMutableArray array];
        for (int i = 0; i < 3; i++) [one addObject:@[ @(pairs[i].ratio), @(pairs[i].theirs), @(pairs[i].ours), format ]];
        [others addObject:one];
        continue;
      }
      for (int i = 0; i < 3; i++) row(i ? "" : [q[@"id"] UTF8String], names[i], pairs[i]);
      // that many of a large object take too much time and memory
      if (request[@"object"] && json(@{@"object" : request[@"object"]}).length < 2000) many("", p, evaluate[@"compiled"], request[@"object"]);
    }

  printf("\n%lu predicates of the fixtures", (unsigned long)others.count);
  if (left) printf(", and %lu left out that are slow or have another answer", (unsigned long)left);
  printf(". The ratio of each is its median, and the slowest three for this library are below.\n\n");
  printf("%-22s %10s %10s %7s %10s %10s %10s   %s\n", "", "Apple", "ours", "ratio", "best tenth", "last tenth", "most", "over 3");
  for (int i = 0; i < 3 && others.count; i++) {
    int n = (int)others.count, over = 0;
    double *all[3];
    for (int k = 0; k < 3; k++) {
      all[k] = malloc(n * sizeof **all);
      for (int j = 0; j < n; j++) all[k][j] = [others[j][i][k] doubleValue];
      qsort(all[k], n, sizeof **all, ascending);
    }
    for (int j = 0; j < n; j++) over += all[0][j] > 3;
    printf("%-22s %10.2f %10.2f %7.2f %10.2f %10.2f %10.2f   %d\n", names[i], at(all[1], n, 0.5), at(all[2], n, 0.5), at(all[0], n, 0.5), at(all[0], n, 0.1), at(all[0], n, 0.9), at(all[0], n, 1), over);
    for (int k = 0; k < 3; k++) free(all[k]);
  }
  for (int i = 0; i < 3; i++) {
    NSArray *slowest = [others sortedArrayUsingComparator:^(NSArray *a, NSArray *b) {
      return [b[i][0] compare:a[i][0]];
    }];
    for (NSUInteger j = 0; j < MIN(3, slowest.count); j++) printf("%s%-22s %6.2f  %s\n", j ? "" : "\n", names[i], [slowest[j][i][0] doubleValue], [cut(slowest[j][i][3]) UTF8String]);
  }
  return 0;
}

int main(int argc, char **argv) {
  @autoreleasepool {
    NSArray<NSString *> *args = NSProcessInfo.processInfo.arguments;
    BOOL timing = args.count > 2 && [args[2] isEqual:@"timing"];
    if (timing) args = [@[ args[0], args[1] ] arrayByAddingObjectsFromArray:[args subarrayWithRange:NSMakeRange(3, args.count - 3)]];
    if (args.count != 2 && args.count != 3 && args.count != 6) {
      fprintf(stderr, "usage: compare questions.ndjson [timing] [release]\n");
      return 2;
    }
    NSString *file = args[1];
    NSOperatingSystemVersion v = NSProcessInfo.processInfo.operatingSystemVersion;
    NSString *here = v.patchVersion ? [NSString stringWithFormat:@"%ld.%ld.%ld", v.majorVersion, v.minorVersion, v.patchVersion] : [NSString stringWithFormat:@"%ld.%ld", v.majorVersion, v.minorVersion];
    NSString *release = args.count > 2 ? args[2] : here;
    NSMutableArray<NSDictionary *> *questions = [NSMutableArray array];
    // a worker only needs its own, and the questions of a run are nearly all about the same values, of which one copy is kept
    NSRange own = args.count == 6 ? NSMakeRange(args[4].integerValue, args[5].integerValue - args[4].integerValue) : NSMakeRange(0, NSUIntegerMax);
    NSMutableDictionary *kept = [NSMutableDictionary dictionary];
    NSData *lines = [NSData dataWithContentsOfFile:file options:NSDataReadingMappedIfSafe error:NULL];
    for (NSUInteger at = 0, end; at < lines.length; at = end + 1) @autoreleasepool {
      const char *line = (const char *)lines.bytes + at, *stop = memchr(line, '\n', lines.length - at);
      end = stop ? at + (NSUInteger)(stop - line) : lines.length;
      if (end == at) continue;
      if (at > 0 && !NSLocationInRange(questions.count, own)) {
        [questions addObject:@{}];
        continue;
      }
      NSMutableDictionary *q = [NSJSONSerialization JSONObjectWithData:[lines subdataWithRange:NSMakeRange(at, end - at)] options:NSJSONReadingMutableContainers error:NULL];
      if (q[@"large"]) {
        kept[@"large"] = q[@"large"];
        continue;
      }
      NSMutableDictionary *asked = [NSJSONSerialization JSONObjectWithData:[q[@"request"] dataUsingEncoding:NSUTF8StringEncoding] options:NSJSONReadingMutableContainers error:NULL];
      if (asked[@"large"]) asked[@"large"] = kept[@"large"];
      for (NSString *name in @[ @"object", @"variables" ]) {
        if ([asked[name] isEqual:kept[name]]) asked[name] = kept[name];
        else kept[name] = asked[name];
      }
      q[@"asked"] = asked;
      q[@"request"] = nil;
      [questions addObject:q];
    }
    if (questions.count == 0) {
      fprintf(stderr, "compare: no questions in %s\n", file.UTF8String);
      return 2;
    }
    if (timing) return measure(questions, release);
    if (args.count == 6) return work(questions, release, args[4].integerValue, args[5].integerValue);

    char program[PATH_MAX];
    uint32_t size = sizeof program;
    _NSGetExecutablePath(program, &size);
    NSString *path = [NSString stringWithUTF8String:program];
    const NSUInteger parts = 4;
    NSMutableArray *got = [NSMutableArray array];
    for (NSUInteger i = 0; i < parts; i++) [got addObject:@[]];
    dispatch_apply(parts, DISPATCH_APPLY_AUTO, ^(size_t i) {
      NSArray *a = answers(path, file, release, questions.count * i / parts, questions.count * (i + 1) / parts);
      @synchronized(got) {
        got[i] = a;
      }
    });
    NSMutableArray<NSDictionary *> *all = [NSMutableArray array];
    for (NSArray *part in got) [all addObjectsFromArray:part];
    if (all.count != questions.count) {
      fprintf(stderr, "compare: %lu answers to %lu questions\n", (unsigned long)all.count, (unsigned long)questions.count);
      return 2;
    }

    NSMutableDictionary<NSString *, NSMutableArray *> *groups = [NSMutableDictionary dictionary];
    NSUInteger same = 0, known = 0, canonicals = 0, texts = 0, ordered = 0;
    for (NSDictionary *a in all) {
      NSDictionary *q = questions[[a[@"i"] unsignedIntegerValue]];
      NSString *kind = nil;
      if (a[@"by order"]) {
        ordered++;
      } else if (![a[@"apple"] isEqual:a[@"ours"]]) {
        NSString *code = [a[@"ours why"] componentsSeparatedByString:@":"].firstObject;
        kind = [NSString stringWithFormat:@"NSPredicate: %@. This library: %@%@", a[@"apple"], a[@"ours"], code ? [NSString stringWithFormat:@" (%@)", code] : @""];
      } else {
        // a null argument is NSNull in NSPredicate's tree, and not the nil that the canonical format writes
        BOOL null = NO;
        for (NSDictionary *argument in q[@"asked"][@"arguments"]) null |= argument[@"value"] == NSNull.null;
        if (a[@"canonical is"] && !null) {
          canonicals++;
          if (![a[@"canonical is"] isEqual:@"equal"]) kind = [NSString stringWithFormat:@"The canonical format is %@ for NSPredicate", a[@"canonical is"]];
        }
        if (!kind && a[@"apple equal"] && a[@"ours equal"] && ![a[@"apple equal"] isEqual:a[@"ours equal"]]) kind = [NSString stringWithFormat:@"With another predicate it is %@ for NSPredicate, and %@ for this library", a[@"apple equal"], a[@"ours equal"]];
      }
      if (a[@"apple text"] && ![a[@"unconfirmed"] boolValue]) texts++;
      if (!kind) kind = textDiffers(a);
      if (!kind) {
        same++;
        continue;
      }
      // where only the answer is known to differ, anything else about the question is still a difference
      BOOL answer = q[@"listed answer"] && [q[@"listed answer"] isEqual:a[@"apple"]] && [@[ @"true", @"false" ] containsObject:a[@"ours"]] && ![a[@"apple"] isEqual:a[@"ours"]];
      if (q[@"listed"] || answer || (q[@"listed text"] && [kind hasPrefix:@"The text"]) || (a[@"gave up"] && [a[@"ours"] isEqual:@"true"])) {
        known++;
        continue;
      }
      if (!groups[kind]) groups[kind] = [NSMutableArray array];
      [groups[kind] addObject:a];
    }
    NSUInteger differences = 0;
    NSUInteger shown = getenv("COMPARE_EXAMPLES") ? (NSUInteger)atoi(getenv("COMPARE_EXAMPLES")) : 3;
    for (NSString *kind in [groups keysSortedByValueUsingComparator:^(NSArray *a, NSArray *b) {
           return a.count == b.count ? NSOrderedSame : a.count > b.count ? NSOrderedAscending : NSOrderedDescending;
         }]) {
      // the shortest formats say most about what differs
      NSArray *g = [groups[kind] sortedArrayUsingComparator:^(NSDictionary *a, NSDictionary *b) {
        return [@(title(questions[[a[@"i"] unsignedIntegerValue]]).length) compare:@(title(questions[[b[@"i"] unsignedIntegerValue]]).length)];
      }];
      differences += g.count;
      printf("%lu  %s\n", (unsigned long)g.count, kind.UTF8String);
      for (NSUInteger i = 0; i < g.count && i < shown; i++) {
        NSDictionary *q = questions[[g[i][@"i"] unsignedIntegerValue]];
        printf("    %s  %s\n", [q[@"id"] UTF8String], cut(title(q)).UTF8String);
        for (NSString *k in @[ @"apple why", @"ours why", @"canonical", @"canonical why" ]) {
          if (g[i][k] && ![kind hasPrefix:@"The text"] && ([k hasPrefix:@"canonical"] == [kind hasPrefix:@"The canonical"])) printf("        %s: %s\n", k.UTF8String, cut(g[i][k]).UTF8String);
        }
        for (NSString *k in @[ @"apple text", @"ours text", @"apple text again", @"ours text again" ]) {
          if (g[i][k] && [kind hasPrefix:@"The text"]) printf("        %s: %s\n", k.UTF8String, cut(g[i][k]).UTF8String);
        }
      }
    }
    printf("%lu questions on macOS %s, the library as %s: %lu with the same answer, %lu known differences, %lu others. %lu canonical formats and %lu texts asked about.\n", (unsigned long)all.count, here.UTF8String, release.UTF8String, (unsigned long)same, (unsigned long)known, (unsigned long)differences, (unsigned long)canonicals, (unsigned long)texts);
    if (ordered) printf("%lu of the same answers are those that NSPredicate has where a set gives its items in the order they have here.\n", (unsigned long)ordered);
    printf("Median time in microseconds: created and evaluated once, NSPredicate %s, this library with its JSON %s; NSPredicate evaluated again %s.\n", median(all, @"apple once").UTF8String, median(all, @"ours once").UTF8String, median(all, @"apple again").UTF8String);
    // The library isn't expected to know everything about a release that no answers were recorded from.
    if (!differences || recorded(here)) return differences ? 1 : 0;
    printf("No answers were recorded from macOS %s, so up to 1 of 1,000 questions may differ.\n", here.UTF8String);
    return differences * 1000 > all.count;
  }
}
