/*
Answers questions about regular expressions with ICU itself, for uregex-compare: reads one question per line and writes one answer per line.

A question is a kind (f for a full match, s for a search for all matches, a for one that stops at the first that doesn't begin where the last one ended), the flags as a number, the region's start and end, whether it has transparent bounds and whether anchoring ones, and the pattern and the text, both as UTF-16 in hexadecimal with a leading x. An answer is the name of an error, "no", or the places of the groups, with -1 for one that took no part, and a bar between two matches. An error after a match comes after another bar.
*/
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unicode/uregex.h>
#include <unicode/utext.h>

static int32_t units(const char *hex, UChar *out) {
    int32_t n = 0;
    for (hex++; *hex; hex += 4) {
        char digits[5] = {hex[0], hex[1], hex[2], hex[3], 0};
        out[n++] = (UChar)strtoul(digits, NULL, 16);
    }
    return n;
}

/*
A text as Foundation gives it to ICU: nothing of it until ICU asks, then all of it, or a part at a time where it is ASCII. This follows CoreFoundation's __CFStringAccess: a part begins where ICU asks, or ends there when ICU goes back, and is larger each time that ICU goes on from an end of the one before. ICU has a matcher for a text that is in one piece and another one for any other, so this decides which one it uses. The two differ where a region divides a surrogate pair, in what \b finds at the end of a text, and in \R.

In the text a is its length, b whether it comes in parts, and c the number of the size that the last part had, from 1.
*/
static UBool give(UText *text, int64_t index, UBool forward) {
    static const int sizes[] = {32, 32, 64, 128, 256, 512};
    int64_t length = text->a, start = 0, end = length;
    index = index < 0 ? 0 : index > length ? length : index;
    if (forward ? index >= text->chunkNativeStart && index < text->chunkNativeLimit : index > text->chunkNativeStart && index <= text->chunkNativeLimit) {
        text->chunkOffset = (int32_t)(index - text->chunkNativeStart);
        return 1;
    }
    if (forward ? index == length && text->chunkNativeLimit == length : index == 0 && text->chunkNativeStart == 0) {
        text->chunkOffset = forward ? text->chunkLength : 0;
        return 0;
    }
    if (text->b) {
        int64_t from_end = forward ? index - text->chunkNativeLimit : text->chunkNativeStart - index;
        int near = text->c > 0 && from_end >= -16 && from_end <= 16;
        text->c = near ? (text->c < 6 ? text->c + 1 : 6) : 1;
        int size = sizes[text->c - 1];
        start = forward ? index : index > size ? index - size : 0;
        end = !forward ? index : index + size < length ? index + size : length;
    }
    text->chunkContents = (const UChar *)text->context + start;
    text->chunkNativeStart = start;
    text->chunkNativeLimit = end;
    text->chunkLength = text->nativeIndexingLimit = (int32_t)(end - start);
    text->chunkOffset = (int32_t)(index - start);
    return 1;
}

static int64_t length_of(UText *text) { return text->a; }

static UText *copy(UText *to, const UText *from, UBool deep, UErrorCode *status) {
    (void)deep;
    to = utext_setup(to, 0, status);
    if (U_FAILURE(*status)) return to;
    to->pFuncs = from->pFuncs;
    to->context = from->context;
    to->a = from->a;
    to->b = from->b;
    to->c = from->c;
    to->chunkContents = from->chunkContents;
    to->chunkNativeStart = from->chunkNativeStart;
    to->chunkNativeLimit = from->chunkNativeLimit;
    to->chunkLength = from->chunkLength;
    to->chunkOffset = from->chunkOffset;
    to->nativeIndexingLimit = from->nativeIndexingLimit;
    return to;
}

static int32_t extract(UText *text, int64_t start, int64_t limit, UChar *to, int32_t capacity, UErrorCode *status) {
    int64_t length = limit - start;
    if (length > capacity) *status = U_BUFFER_OVERFLOW_ERROR;
    if (to) memcpy(to, (const UChar *)text->context + start, sizeof(UChar) * (size_t)(length < capacity ? length : capacity));
    give(text, limit, 1);
    return (int32_t)length;
}

static void open_text(UText *text, const UChar *units, int32_t length, UErrorCode *status) {
    static const UTextFuncs functions = {.tableSize = sizeof(UTextFuncs), .clone = copy, .nativeLength = length_of, .access = give, .extract = extract};
    int ascii = 1;
    for (int32_t i = 0; i < length; i++) ascii &= units[i] < 0x80;
    utext_setup(text, 0, status);
    text->pFuncs = &functions;
    text->context = units;
    text->a = length;
    text->b = ascii;
    text->chunkContents = units;
}

int main(void) {
    static char kind[2], pattern_hex[1 << 16], text_hex[1 << 16];
    static UChar pattern[1 << 14], text[1 << 14];
    unsigned flags;
    int start, end, transparent, anchoring;
    setvbuf(stdout, NULL, _IOLBF, 1 << 16);
    while (scanf("%1s %u %d %d %d %d %65535s %65535s", kind, &flags, &start, &end, &transparent, &anchoring, pattern_hex, text_hex) == 8) {
        int32_t pattern_length = units(pattern_hex, pattern), text_length = units(text_hex, text);
        UErrorCode status = U_ZERO_ERROR;
        URegularExpression *regex = uregex_open(pattern, pattern_length, flags, NULL, &status);
        if (U_FAILURE(status)) {
            puts(u_errorName(status));
            continue;
        }
        UText pieces = UTEXT_INITIALIZER;
        if (*kind == 'f') {
            utext_openUChars(&pieces, text, text_length, &status);
        } else {
            open_text(&pieces, text, text_length, &status);
        }
        uregex_setTimeLimit(regex, 50, &status);
        uregex_setUText(regex, &pieces, &status);
        uregex_useTransparentBounds(regex, (UBool)transparent, &status);
        uregex_useAnchoringBounds(regex, (UBool)anchoring, &status);
        uregex_setRegion(regex, start, end, &status);
        int count = 0, expected = start;
        for (;;) {
            UBool found = *kind == 'f' ? uregex_matches(regex, -1, &status) : uregex_findNext(regex, &status);
            if (U_FAILURE(status) || !found) break;
            // as NSMatchingAnchored does it
            if (*kind == 'a' && uregex_start(regex, 0, &status) != expected) break;
            expected = uregex_end(regex, 0, &status);
            printf("%s", count++ ? " | " : "");
            for (int32_t group = 0; group <= uregex_groupCount(regex, &status); group++) {
                int32_t from = uregex_start(regex, group, &status), to = uregex_end(regex, group, &status);
                // one that ends before it starts is as good as none
                printf("%s%d-%d", group ? " " : "", to < from ? -1 : from, to < from ? -1 : to);
            }
            if (*kind == 'f') break;
            // a match that ends before it starts can come again and again
            if (count > 10000) {
                status = U_REGEX_TIME_OUT;
                break;
            }
        }
        if (U_FAILURE(status)) {
            printf("%s%s\n", count ? " | " : "", u_errorName(status));
        } else {
            puts(count ? "" : "no");
        }
        uregex_close(regex);
        utext_close(&pieces);
    }
}
