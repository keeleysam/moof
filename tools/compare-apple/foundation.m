/*
foundation asks this Mac's NSRegularExpression and compare:options: and this library the same questions, and prints where they differ, or with record what the Mac answers.

Usage: foundation questions.ndjson [record]

A line of questions.ndjson is {"op", "request"}, an operation of spec/foundation/wire.md and its request (`spec-tool foundation`). The Mac's answer is written as the library would write it, and the two are compared as text.

ICU has no time limit here and some patterns take it hours, so the Mac's answers come from a worker, which is this program again (foundation questions.ndjson worker first). It writes a line before it asks a question and one with the answer. Where it takes too long it ends, and the parent starts another one after that question.
*/
#import <Foundation/Foundation.h>
#include <unistd.h>

#include "moof.h"

static const unsigned kMicroseconds = 300000;

// Half of a surrogate pair is an escape in the JSON, which NSJSONSerialization refuses, and it leaves out a U+FEFF that begins a string. While the JSON is read they are characters of a private plane.
static const UTF32Char kHalf = 0x100000, kFeff = 0x100800;

static void append(NSMutableString *s, UTF32Char c) {
  c = CFSwapInt32HostToLittle(c);
  [s appendString:[[NSString alloc] initWithBytes:&c length:4 encoding:NSUTF32LittleEndianStringEncoding]];
}

static NSString *withoutHalves(NSString *line) {
  NSMutableString *out = [NSMutableString string];
  for (NSUInteger i = 0; i < line.length; i++) {
    unichar c = [line characterAtIndex:i];
    if (c == 0xfeff) {
      append(out, kFeff);
      continue;
    }
    if (c != '\\') {
      [out appendFormat:@"%C", c];
      continue;
    }
    unsigned unit = 0;
    if (i + 6 <= line.length && [line characterAtIndex:i + 1] == 'u' && [[NSScanner scannerWithString:[line substringWithRange:NSMakeRange(i + 2, 4)]] scanHexInt:&unit] && (unit & 0xf800) == 0xd800) {
      append(out, kHalf + unit - 0xd800);
      i += 5;
      continue;
    }
    [out appendString:[line substringWithRange:NSMakeRange(i, 2)]];
    i++;
  }
  return out;
}

static NSString *withHalves(NSString *s) {
  NSMutableData *units = [NSMutableData data];
  for (NSUInteger i = 0; i < s.length; i++) {
    unichar c = [s characterAtIndex:i], next = i + 1 < s.length ? [s characterAtIndex:i + 1] : 0;
    if (c >= 0xdbc0 && c <= 0xdbc2) {
      UTF32Char private = CFStringGetLongCharacterForSurrogatePair(c, next);
      c = private == kFeff ? 0xfeff : (unichar)(private - kHalf + 0xd800);
      i++;
    }
    [units appendBytes:&c length:2];
  }
  return [[NSString alloc] initWithCharacters:units.bytes length:units.length / 2];
}

// quoted is a string as the library writes one in JSON.
static NSString *quoted(NSString *s) {
  NSMutableString *out = [NSMutableString stringWithString:@"\""];
  for (NSUInteger i = 0; i < s.length; i++) {
    unichar c = [s characterAtIndex:i];
    static const char *escapes = "\b\t\n\f\r\"\\", *letters = "btnfr\"\\";
    const char *escape = c && c < 128 ? strchr(escapes, c) : NULL;
    if (escape) {
      [out appendFormat:@"\\%c", letters[escape - escapes]];
    } else if (c < 32) {
      [out appendFormat:@"\\u%04x", c];
    } else if (CFStringIsSurrogateHighCharacter(c) && i + 1 < s.length && CFStringIsSurrogateLowCharacter([s characterAtIndex:i + 1])) {
      [out appendString:[s substringWithRange:NSMakeRange(i++, 2)]];
    } else {
      [out appendFormat:(c & 0xf800) == 0xd800 ? @"\\u%04x" : @"%C", c];
    }
  }
  return [out stringByAppendingString:@"\""];
}

static NSString *text(NSDictionary *request, NSString *name) { return withHalves(request[name]); }

static NSRange rangeIn(NSDictionary *request, NSString *s) {
  NSArray<NSNumber *> *range = request[@"range"];
  return range ? NSMakeRange(range[0].unsignedIntegerValue, range[1].unsignedIntegerValue) : NSMakeRange(0, s.length);
}

static NSString *pairs(NSTextCheckingResult *match) {
  NSMutableArray *all = [NSMutableArray array];
  for (NSUInteger i = 0; i < match.numberOfRanges; i++) {
    NSRange r = [match rangeAtIndex:i];
    [all addObject:r.location == NSNotFound ? @"-1,0" : [NSString stringWithFormat:@"%lu,%lu", r.location, r.length]];
  }
  return [NSString stringWithFormat:@"[%@]", [all componentsJoinedByString:@","]];
}

// information is the number of groups and the numbers of the names that the question asks about: a Mac can't list the names of a pattern, but it knows the range of each in a result.
static NSString *information(NSRegularExpression *regex, NSArray<NSString *> *names) {
  NSUInteger count = regex.numberOfCaptureGroups + 1;
  NSRange *ranges = calloc(count, sizeof(NSRange));
  for (NSUInteger i = 0; i < count; i++) ranges[i] = NSMakeRange(i, 1);
  NSTextCheckingResult *result = [NSTextCheckingResult regularExpressionCheckingResultWithRanges:ranges count:count regularExpression:regex];
  free(ranges);
  NSMutableArray *found = [NSMutableArray array];
  for (NSString *name in names) {
    NSRange r = [result rangeWithName:name];
    if (r.location != NSNotFound) [found addObject:[NSString stringWithFormat:@"%@:%lu", quoted(name), r.location]];
  }
  return [NSString stringWithFormat:@"{\"groups\":%lu,\"names\":{%@}}", count - 1, [found componentsJoinedByString:@","]];
}

// appleAnswer is the Mac's answer, or the code of the error that the library has where the Mac refuses the question, or "gave up" where ICU had an error while matching, which ends a search without telling.
static NSString *appleAnswer(NSString *op, NSDictionary *request) {
  if ([op isEqual:@"string_compare"]) {
    NSString *a = text(request, @"a");
    // a string is the same as itself on a Mac, whatever the range is, and two short ones are often one object, so this one is another
    NSString *b = [text(request, @"b") mutableCopy];
    return [NSString stringWithFormat:@"{\"result\":%ld}", (long)[a compare:b options:[request[@"options"] unsignedIntegerValue] range:rangeIn(request, a)]];
  }
  NSString *s = text(request, @"string");
  if ([op isEqual:@"regex_escape"]) {
    NSString *escaped = [request[@"template"] boolValue] ? [NSRegularExpression escapedTemplateForString:s] : [NSRegularExpression escapedPatternForString:s];
    return [NSString stringWithFormat:@"{\"string\":%@}", quoted(escaped)];
  }
  NSRegularExpression *regex = [NSRegularExpression regularExpressionWithPattern:text(request, @"pattern") options:[request[@"options"] unsignedIntegerValue] error:NULL];
  if (regex == nil) return @"regex-invalid";
  if ([op isEqual:@"regex_info"]) return information(regex, @[ @"n", @"nn", @"year" ]);
  NSString *template = text(request, @"template") ?: @"";
  if ([op isEqual:@"regex_replacement"]) {
    NSArray<NSNumber *> *flat = request[@"match"];
    NSRange *ranges = calloc(flat.count / 2, sizeof(NSRange));
    for (NSUInteger i = 0; i < flat.count / 2; i++) ranges[i] = NSMakeRange(flat[2 * i].integerValue < 0 ? NSNotFound : flat[2 * i].unsignedIntegerValue, flat[2 * i + 1].unsignedIntegerValue);
    NSTextCheckingResult *result = [NSTextCheckingResult regularExpressionCheckingResultWithRanges:ranges count:flat.count / 2 regularExpression:regex];
    free(ranges);
    return [NSString stringWithFormat:@"{\"string\":%@}", quoted([regex replacementStringForResult:result inString:s offset:[request[@"offset"] integerValue] template:template])];
  }
  NSRange range = rangeIn(request, s);
  NSMatchingOptions options = [request[@"matchingOptions"] unsignedIntegerValue];
  __block BOOL gaveUp = NO;
  NSUInteger limit = request[@"limit"] ? [request[@"limit"] unsignedIntegerValue] : NSUIntegerMax;
  NSMutableArray *matches = [NSMutableArray array];
  [regex enumerateMatchesInString:s
                          options:options | NSMatchingReportCompletion
                            range:range
                       usingBlock:^(NSTextCheckingResult *match, NSMatchingFlags flags, BOOL *stop) {
                         gaveUp |= (flags & NSMatchingInternalError) != 0;
                         if (match) [matches addObject:pairs(match)];
                         if (matches.count >= limit) *stop = YES;
                       }];
  if (gaveUp) return @"gave up";
  if ([op isEqual:@"regex_count"]) return [NSString stringWithFormat:@"{\"count\":%lu}", [regex numberOfMatchesInString:s options:options range:range]];
  if ([op isEqual:@"regex_replace"]) {
    NSString *replaced = [regex stringByReplacingMatchesInString:s options:options range:range withTemplate:template];
    return [NSString stringWithFormat:@"{\"string\":%@,\"count\":%lu}", quoted(replaced), matches.count];
  }
  if (limit == 1) {
    NSTextCheckingResult *first = [regex firstMatchInString:s options:options range:range];
    matches = first ? [@[ pairs(first) ] mutableCopy] : [NSMutableArray array];
  }
  return [NSString stringWithFormat:@"{\"matches\":[%@]}", [matches componentsJoinedByString:@","]];
}

static void work(NSArray<NSString *> *lines, NSUInteger first) {
  for (NSUInteger i = first; i < lines.count; i++) {
    @autoreleasepool {
      printf("%lu\n", i);
      fflush(stdout);
      ualarm(kMicroseconds, 0);
      NSDictionary *q = [NSJSONSerialization JSONObjectWithData:[withoutHalves(lines[i]) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
      NSString *answer;
      @try {
        answer = appleAnswer(q[@"op"], q[@"request"]);
      } @catch (NSException *e) {
        answer = @"range-outside-string";
      }
      printf("\t%s\n", answer.UTF8String);
    }
  }
}

static NSArray<NSString *> *linesOf(NSData *data) {
  NSMutableArray *lines = [[[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] componentsSeparatedByString:@"\n"] mutableCopy];
  [lines removeLastObject];
  return lines;
}

// appleAnswers has a null for a question that took too long.
static NSArray *appleAnswers(NSString *program, NSString *file, NSUInteger count) {
  NSMutableArray *answers = [NSMutableArray array];
  while (answers.count < count) {
    NSTask *task = [NSTask new];
    NSPipe *pipe = [NSPipe pipe];
    task.executableURL = [NSURL fileURLWithPath:program];
    task.arguments = @[ file, @"worker", @(answers.count).stringValue ];
    task.standardOutput = pipe;
    [task launchAndReturnError:NULL];
    NSData *data = [pipe.fileHandleForReading readDataToEndOfFile];
    [task waitUntilExit];
    if (data.length == 0) {
      fprintf(stderr, "foundation: the worker gave no answer\n");
      exit(2);
    }
    for (NSString *line in linesOf(data))
      if ([line hasPrefix:@"\t"]) [answers addObject:[line substringFromIndex:1]];
    if (answers.count < count) [answers addObject:NSNull.null];
  }
  return answers;
}

static NSString *ourAnswer(NSString *op, NSString *request) {
  NSData *d = [request dataUsingEncoding:NSUTF8StringEncoding];
  size_t length = 0;
  uint8_t *a = moof_call_json((const uint8_t *)op.UTF8String, strlen(op.UTF8String), d.bytes, d.length, &length);
  NSString *answer = [[NSString alloc] initWithBytesNoCopy:a length:length encoding:NSUTF8StringEncoding deallocator:^(void *bytes, NSUInteger n) { moof_free(bytes, n); }];
  static NSString *start = @"{\"error\":{\"code\":\"";
  return [answer hasPrefix:start] ? [[answer substringFromIndex:start.length] componentsSeparatedByString:@"\""][0] : answer;
}

int main(int argc, char **argv) {
  @autoreleasepool {
    NSString *file = @(argv[1]);
    NSArray<NSString *> *lines = linesOf([NSData dataWithContentsOfFile:file]);
    if (argc > 3) {
      work(lines, strtoul(argv[3], NULL, 10));
      return 0;
    }
    BOOL record = argc > 2;
    NSArray *answers = appleAnswers(@(argv[0]), file, lines.count);
    NSUInteger refused = 0, gaveUp = 0, slow = 0, different = 0;
    for (NSUInteger i = 0; i < lines.count; i++) {
      @autoreleasepool {
        // {"op":"...","request":...}
        NSString *line = lines[i], *op = [line componentsSeparatedByString:@"\""][3];
        NSUInteger start = NSMaxRange([line rangeOfString:@"\"request\":"]);
        NSString *request = [line substringWithRange:NSMakeRange(start, line.length - start - 1)];
        NSString *apple = answers[i], *ours = ourAnswer(op, request);
        if ((id)apple == NSNull.null) {
          slow++;
          continue;
        }
        if ([apple isEqual:@"gave up"]) {
          gaveUp++;
          continue;
        }
        BOOL error = ![apple hasPrefix:@"{"];
        refused += error;
        if (record) printf("%s,%s%s}\n", [line substringToIndex:line.length - 1].UTF8String, error ? "\"error\":" : "\"response\":", (error ? quoted(apple) : apple).UTF8String);
        if ([apple isEqual:ours]) continue;
        if (different++ < 40) fprintf(stderr, "%s %s\n    Mac:  %s\n    ours: %s\n", op.UTF8String, request.UTF8String, apple.UTF8String, ours.UTF8String);
      }
    }
    fprintf(stderr, "%lu questions: %lu that both refuse or only one, %lu where ICU gave up, %lu too slow for the Mac, %lu different\n", lines.count, refused, gaveUp, slow, different);
    return different != 0;
  }
}
