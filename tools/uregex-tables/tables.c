/*
Writes the Unicode tables of the regular expression engine, and the file its tests compare them with, from ICU 78.

Usage: tables <tables.rs> <properties.tsv>, or tables --apple <apple.rs> when it is linked with macOS's own ICU. See build.sh.

The tables are made from ICU's functions for single properties (u_getIntPropertyValue and the like). The expected values in the test file are made by the functions that read names (uset_applyPropertyAlias, and the regular expression engine for the forms only it has), so that the two come from different places.
*/

#include <inttypes.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "unicode/uchar.h"
#include "unicode/uregex.h"
#include "unicode/uscript.h"
#include "unicode/uset.h"
#include "unicode/ustring.h"
#include "unicode/uvernum.h"

#if U_ICU_VERSION_MAJOR_NUM != 78
#error "The tables are those of ICU 78."
#endif

#define CODE_POINTS 0x110000
#define WORDS (CODE_POINTS / 64)
#define MAX_NAMES 8
#define INDEX_EVERY 16

static FILE *rs, *tsv;

static void die(const char *format, ...) {
  va_list args;
  va_start(args, format);
  vfprintf(stderr, format, args);
  va_end(args);
  fputc('\n', stderr);
  exit(1);
}

static void check(UErrorCode error, const char *what) {
  if (U_FAILURE(error)) die("%s: %s", what, u_errorName(error));
}

static void *allocate(size_t size) {
  void *p = calloc(1, size);
  if (!p) die("out of memory");
  return p;
}

/* A growing string of bytes. */
typedef struct {
  uint8_t *data;
  size_t length, capacity;
} Bytes;

static void put(Bytes *b, uint8_t byte) {
  if (b->length == b->capacity) {
    b->capacity = b->capacity ? b->capacity * 2 : 256;
    b->data = realloc(b->data, b->capacity);
    if (!b->data) die("out of memory");
  }
  b->data[b->length++] = byte;
}

static void put_varint(Bytes *b, uint32_t n) {
  for (; n >= 0x80; n >>= 7) put(b, (uint8_t)(n | 0x80));
  put(b, (uint8_t)n);
}

static size_t total_bytes;

static void write_bytes(const char *name, const Bytes *b) {
  fprintf(rs, "pub(crate) static %s: &[u8] = b\"", name);
  for (size_t i = 0; i < b->length; i++) {
    uint8_t c = b->data[i];
    if (c >= 0x20 && c < 0x7f && c != '"' && c != '\\') {
      fputc(c, rs);
    } else {
      fprintf(rs, "\\x%02x", c);
    }
  }
  fprintf(rs, "\";\n");
  total_bytes += b->length;
}

/* Sets of code points as bitmaps. */

static void set_bit(uint64_t *set, int32_t c) { set[c >> 6] |= (uint64_t)1 << (c & 63); }

static bool get_bit(const uint64_t *set, int32_t c) { return set[c >> 6] >> (c & 63) & 1; }

/* The numbers at which membership changes, written as the differences between them. */
static void put_boundaries(Bytes *b, const uint64_t *set) {
  bool inside = false;
  uint32_t previous = 0;
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    if (get_bit(set, c) != inside) {
      inside = !inside;
      put_varint(b, (uint32_t)c - previous);
      previous = (uint32_t)c;
    }
  }
}

/* A partition of the code points: each has one value, written as runs of equal values. */
typedef struct {
  uint16_t *values;
  int bits;
  Bytes bytes;
  uint32_t *index; /* pairs of first code point and offset */
  size_t index_length;
} Partition;

static void encode(Partition *p) {
  int max = 0;
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    if (p->values[c] > max) max = p->values[c];
  }
  for (p->bits = 1; max >> p->bits; p->bits++) {}
  p->index = allocate(sizeof(uint32_t) * 2 * 8192);
  size_t runs = 0;
  for (int32_t c = 0; c < CODE_POINTS;) {
    int32_t end = c + 1;
    while (end < CODE_POINTS && p->values[end] == p->values[c]) end++;
    if (runs % INDEX_EVERY == 0) {
      if (p->index_length == 8192) die("index too long");
      p->index[2 * p->index_length] = (uint32_t)c;
      p->index[2 * p->index_length + 1] = (uint32_t)p->bytes.length;
      p->index_length++;
    }
    runs++;
    put_varint(&p->bytes, (uint32_t)(end - c - 1) << p->bits | p->values[c]);
    c = end;
  }
}

static Partition *partition_new(void) {
  Partition *p = allocate(sizeof *p);
  p->values = allocate(sizeof(uint16_t) * CODE_POINTS);
  return p;
}

static void write_partition(const char *name, Partition *p, bool indexed) {
  encode(p);
  fprintf(rs, "pub(crate) static %s: Partition = Partition { bits: %d, runs: %s_RUNS };\n", name, p->bits, name);
  char runs[96];
  snprintf(runs, sizeof runs, "%s_RUNS", name);
  write_bytes(runs, &p->bytes);
  if (indexed) {
    fprintf(rs, "pub(crate) static %s_INDEX: &[(u32, u16)] = &[", name);
    for (size_t i = 0; i < p->index_length; i++) {
      if (p->index[2 * i + 1] > 0xffff) die("offset too large in %s", name);
      fprintf(rs, "(%u, %u), ", p->index[2 * i], p->index[2 * i + 1]);
    }
    fprintf(rs, "];\n");
    total_bytes += p->index_length * 8;
  }
}

/* Names of properties and of their values. */

/* Lower case, without the characters that loose matching ignores. */
static void normalize(char *to, const char *from) {
  for (; *from; from++) {
    char c = *from;
    if (c == '-' || c == '_' || c == ' ' || (c >= 9 && c <= 13)) continue;
    *to++ = c >= 'A' && c <= 'Z' ? (char)(c - 'A' + 'a') : c;
  }
  *to = 0;
}

typedef struct {
  const char *long_name, *short_name; /* as ICU writes them, never null */
  char normal[MAX_NAMES][80];
  int count;
} Names;

static bool collect_names(Names *names, UProperty property, int32_t value, bool is_value) {
  memset(names, 0, sizeof *names);
  for (int choice = 0; choice < MAX_NAMES; choice++) {
    const char *name = is_value ? u_getPropertyValueName(property, value, (UPropertyNameChoice)choice)
                                : u_getPropertyName(property, (UPropertyNameChoice)choice);
    if (!name) continue;
    if (strlen(name) >= 80 || strpbrk(name, ",;")) die("unexpected name %s", name);
    if (choice == U_SHORT_PROPERTY_NAME) names->short_name = name;
    if (choice == U_LONG_PROPERTY_NAME) names->long_name = name;
    char normal[80];
    normalize(normal, name);
    bool seen = false;
    for (int i = 0; i < names->count; i++) seen |= !strcmp(names->normal[i], normal);
    if (!seen) strcpy(names->normal[names->count++], normal);
  }
  if (!names->long_name) names->long_name = names->short_name;
  if (!names->short_name) names->short_name = names->long_name;
  return names->count > 0;
}

static void put_text(Bytes *b, const char *text) {
  while (*text) put(b, (uint8_t)*text++);
}

/* Appends "name,name" for one record of a list. */
static void put_names(Bytes *b, const Names *names) {
  for (int i = 0; i < names->count; i++) {
    if (i) put(b, ',');
    put_text(b, names->normal[i]);
  }
}

static void write_names(const char *name, Bytes *b) {
  fprintf(rs, "pub(crate) static %s: &str = \"%.*s\";\n", name, (int)b->length, (char *)b->data);
  total_bytes += b->length;
}

/* The values of a property whose values are the numbers from 0, in records separated by semicolons. */
static void write_value_names(const char *name, UProperty property, int32_t max) {
  Bytes b = {0};
  for (int32_t v = 0; v <= max; v++) {
    Names names;
    if (v) put(&b, ';');
    if (collect_names(&names, property, v, true)) put_names(&b, &names);
  }
  write_names(name, &b);
}

/* Checksums */

static uint64_t fnv_u32(uint64_t hash, uint32_t n) {
  for (int i = 0; i < 4; i++) {
    hash = (hash ^ (n >> (8 * i) & 0xff)) * 0x100000001b3u;
  }
  return hash;
}

#define FNV_START 0xcbf29ce484222325u

static void set_sum(const USet *set, uint32_t *count, uint64_t *hash) {
  *count = 0;
  *hash = FNV_START;
  int32_t items = uset_getItemCount(set);
  for (int32_t i = 0; i < items; i++) {
    UChar32 first, last;
    UChar string[64];
    UErrorCode error = U_ZERO_ERROR;
    int32_t length = uset_getItem(set, i, &first, &last, string, 64, &error);
    check(error, "uset_getItem");
    if (length) die("a string is left in a set");
    *count += (uint32_t)(last - first + 1);
    *hash = fnv_u32(fnv_u32(*hash, (uint32_t)first), (uint32_t)last);
  }
}

/* The set of \p{property=value}, or of \p{property} when value is empty, without and with case closure. */
static void test_line(const char *long_property, const char *short_property, const char *long_value, const char *short_value) {
  UErrorCode error = U_ZERO_ERROR;
  UChar property[128], value[128];
  u_uastrcpy(property, long_property);
  u_uastrcpy(value, long_value);
  USet *set = uset_openEmpty();
  uset_applyPropertyAlias(set, property, -1, value, -1, &error);
  if (U_FAILURE(error)) die("\\p{%s=%s}: %s", long_property, long_value, u_errorName(error));
  uset_removeAllStrings(set);
  uint32_t count, closed_count;
  uint64_t hash, closed_hash;
  set_sum(set, &count, &hash);
  uset_closeOver(set, USET_CASE_INSENSITIVE);
  uset_removeAllStrings(set);
  set_sum(set, &closed_count, &closed_hash);
  uset_close(set);
  fprintf(tsv, "set\t%s\t%s\t%s\t%s\t%u\t%016" PRIx64 "\t%u\t%016" PRIx64 "\n", long_property, short_property, long_value, short_value, count, hash, closed_count, closed_hash);
}

/* The set a regular expression gives a form, found by matching it against every code point. */
static USet *regex_set(const char *form, uint32_t flags, const UChar *text, int32_t length) {
  char pattern[128];
  snprintf(pattern, sizeof pattern, "\\p{%s}+", form);
  UErrorCode error = U_ZERO_ERROR;
  URegularExpression *regex = uregex_openC(pattern, flags, NULL, &error);
  if (U_FAILURE(error)) die("%s: %s", pattern, u_errorName(error));
  USet *set = uset_openEmpty();
  uregex_setText(regex, text, length, &error);
  while (uregex_findNext(regex, &error)) {
    int32_t start = uregex_start(regex, 0, &error), end = uregex_end(regex, 0, &error);
    for (int32_t i = start; i < end;) {
      UChar32 c;
      U16_NEXT(text, i, end, c);
      uset_add(set, c);
    }
  }
  check(error, pattern);
  /* A surrogate on its own, so that two of them never make one character. */
  for (UChar32 c = 0xd800; c <= 0xdfff; c++) {
    UChar one = (UChar)c;
    uregex_setText(regex, &one, 1, &error);
    if (uregex_matches(regex, -1, &error)) uset_add(set, c);
  }
  check(error, pattern);
  uregex_close(regex);
  return set;
}

static void special_lines(void) {
  static const char *forms[] = {
      "word", "Word", "WORD", "all", "InBasicLatin", "InGreek", "In Greek and Coptic", "InLatin-1_Supplement", "InKatakana",
      "IsL", "IsLu", "IsLatin", "IsGreek", "IsAlphabetic", "IsWhite_Space", "IsUppercase", "IsAssigned", "Isassigned", "IsASSIGNED",
      "IsTitleCase", "IsTitlecase", "IsAny", "IsASCII", "IsEmoji", "IsIdeographic", "javaDefined", "javaDigit", "javaIdentifierIgnorable",
      "javaISOControl", "javaJavaIdentifierPart", "javaJavaIdentifierStart", "javaLetter", "javaLetterOrDigit", "javaLowerCase",
      "javaMirrored", "javaSpaceChar", "javaSupplementaryCodePoint", "javaTitleCase", "javaUnicodeIdentifierStart",
      "javaUnicodeIdentifierPart", "javaUpperCase", "javaValidCodePoint", "javaWhitespace", "ANY", "any", "ascii", "Assigned", "as_signed",
      "Lu", "L", "Latin", "sc=Latn", "scx=Latn", "blk=Greek", "gc=Lu", "ccc=230", "ccc=2.3e2", "ccc= 0x0A", "Alphabetic=no", "age=3",
      "age=3.0.9", "age=V3_0", "nv=0.5", "nv=-123456789", "Lu=", "gc=punct", "digit", "alpha", "alnum", "blank", "cntrl", "graph",
      "lower", "print", "punct", "space", "upper", "xdigit", " Greek ", "g-r_e E k", "Emoji_Keycap_Sequence", "RGI_Emoji",
  };
  /* Every code point but the surrogates, in order. */
  UChar *text = allocate(sizeof(UChar) * CODE_POINTS * 2);
  int32_t length = 0;
  for (UChar32 c = 0; c < CODE_POINTS; c++) {
    if (c < 0xd800 || c > 0xdfff) U16_APPEND_UNSAFE(text, length, c);
  }
  for (size_t i = 0; i < sizeof forms / sizeof *forms; i++) {
    USet *plain = regex_set(forms[i], 0, text, length);
    USet *ignoring_case = regex_set(forms[i], UREGEX_CASE_INSENSITIVE, text, length);
    uint32_t count, closed_count;
    uint64_t hash, closed_hash;
    set_sum(plain, &count, &hash);
    set_sum(ignoring_case, &closed_count, &closed_hash);
    fprintf(tsv, "form\t%s\t%u\t%016" PRIx64 "\t%u\t%016" PRIx64 "\n", forms[i], count, hash, closed_count, closed_hash);
    uset_close(plain);
    uset_close(ignoring_case);
  }
  free(text);
}

/* Runs of code points that are mapped by adding the same number, one or two apart. */
typedef struct {
  uint32_t first, count, stride;
  int32_t delta;
} Run;

typedef struct {
  int32_t delta, from;
} Mapping;

static int by_delta(const void *a, const void *b) {
  const Mapping *x = a, *y = b;
  if (x->delta != y->delta) return x->delta < y->delta ? -1 : 1;
  return (x->from > y->from) - (x->from < y->from);
}

static int by_first(const void *a, const void *b) {
  const Run *x = a, *y = b;
  if (x->first != y->first) return x->first < y->first ? -1 : 1;
  return (x->delta > y->delta) - (x->delta < y->delta);
}

/* Each run is two words: the first code point, the number of code points and whether they are two apart; and the number added. */
static void write_runs(const char *name, Mapping *mappings, size_t n) {
  qsort(mappings, n, sizeof *mappings, by_delta);
  Run *runs = allocate(sizeof *runs * (n + 1));
  size_t length = 0;
  for (size_t i = 0; i < n;) {
    Run run = {(uint32_t)mappings[i].from, 1, 1, mappings[i].delta};
    size_t j = i + 1;
    if (j < n && mappings[j].delta == run.delta && mappings[j].from - mappings[i].from <= 2) {
      run.stride = (uint32_t)(mappings[j].from - mappings[i].from);
      while (j < n && mappings[j].delta == run.delta && mappings[j].from == mappings[j - 1].from + (int32_t)run.stride && run.count < 1023) {
        run.count++;
        j++;
      }
    }
    runs[length++] = run;
    i = j;
  }
  qsort(runs, length, sizeof *runs, by_first);
  fprintf(rs, "pub(crate) static %s: &[(u32, i32)] = &[", name);
  for (size_t i = 0; i < length; i++) {
    uint32_t word = runs[i].first | runs[i].count << 21 | (uint32_t)(runs[i].stride == 2) << 31;
    fprintf(rs, "(0x%x, %d), ", word, runs[i].delta);
  }
  fprintf(rs, "];\n");
  total_bytes += length * 8;
  free(runs);
}

static void case_tables(void) {
  Mapping *closure = allocate(sizeof *closure * 16384), *folding = allocate(sizeof *folding * 4096);
  size_t closures = 0, foldings = 0, full = 0;
  uint64_t closure_hash = FNV_START, fold_hash = FNV_START;
  USet *set = uset_openEmpty();
  fprintf(rs, "pub(crate) static FULL_FOLDS: &[[u16; 4]] = &[");
  for (UChar32 c = 0; c < CODE_POINTS; c++) {
    uset_clear(set);
    uset_add(set, c);
    uset_closeOver(set, USET_CASE_INSENSITIVE);
    uset_removeAllStrings(set);
    if (!uset_contains(set, c)) die("U+%04X is not in its own closure", c);
    int32_t size = uset_size(set);
    /* ICU only closes the case-sensitive members of a large set, which gives the same as long as no other character has a closure. */
    if (size > 1 && !u_hasBinaryProperty(c, UCHAR_CASE_SENSITIVE)) die("U+%04X has a closure and is not case sensitive", c);
    for (int32_t i = 0; i < size; i++) {
      UChar32 other = uset_charAt(set, i);
      if (other != c) {
        if (closures == 16384) die("too many closures");
        closure[closures++] = (Mapping){other - c, c};
      }
    }
    uint32_t count;
    uint64_t ignored;
    set_sum(set, &count, &ignored);
    for (int32_t i = 0; i < uset_getItemCount(set); i++) {
      UChar32 first, last;
      UErrorCode error = U_ZERO_ERROR;
      uset_getItem(set, i, &first, &last, NULL, 0, &error);
      check(error, "uset_getItem");
      closure_hash = fnv_u32(fnv_u32(closure_hash, (uint32_t)first), (uint32_t)last);
    }

    if (c >= 0xd800 && c <= 0xdfff) continue;
    UChar from[2], to[8];
    int32_t length = 0;
    U16_APPEND_UNSAFE(from, length, c);
    UErrorCode error = U_ZERO_ERROR;
    int32_t folded = u_strFoldCase(to, 8, from, length, U_FOLD_CASE_DEFAULT, &error);
    check(error, "u_strFoldCase");
    UChar32 points[4];
    int n = 0;
    for (int32_t i = 0; i < folded; n++) U16_NEXT(to, i, folded, points[n]);
    fold_hash = fnv_u32(fold_hash, (uint32_t)n);
    for (int i = 0; i < n; i++) fold_hash = fnv_u32(fold_hash, (uint32_t)points[i]);
    if (n == 1) {
      if (points[0] != c) folding[foldings++] = (Mapping){points[0] - c, c};
    } else {
      if (n > 3 || folded != n || c > 0xffff) die("unexpected full folding of U+%04X", c);
      fprintf(rs, "[0x%x, 0x%x, 0x%x, 0x%x], ", c, points[0], points[1], n > 2 ? points[2] : 0);
      full++;
    }
  }
  fprintf(rs, "];\n");
  total_bytes += full * 8;
  uset_close(set);
  write_runs("CLOSURE", closure, closures);
  write_runs("FOLDS", folding, foldings);
  fprintf(tsv, "closure\t%016" PRIx64 "\n", closure_hash);
  fprintf(tsv, "fold\t%016" PRIx64 "\n", fold_hash);
}

/* General categories */

static const struct {
  uint32_t mask;
} groups[] = {{U_GC_C_MASK}, {U_GC_L_MASK}, {U_GC_LC_MASK}, {U_GC_M_MASK}, {U_GC_N_MASK}, {U_GC_P_MASK}, {U_GC_S_MASK}, {U_GC_Z_MASK}};

#define CATEGORIES U_CHAR_CATEGORY_COUNT

static void general_category(uint64_t **categories) {
  Partition *gc = partition_new();
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    gc->values[c] = (uint16_t)u_charType(c);
    set_bit(categories[gc->values[c]], c);
  }
  write_partition("GENERAL_CATEGORY", gc, false);

  uint32_t masks[CATEGORIES + 8];
  int n = 0;
  for (int i = 0; i < CATEGORIES; i++) masks[n++] = (uint32_t)1 << i;
  for (size_t i = 0; i < sizeof groups / sizeof *groups; i++) masks[n++] = groups[i].mask;
  Bytes b = {0};
  fprintf(rs, "pub(crate) static CATEGORY_MASKS: &[u32] = &[");
  for (int i = 0; i < n; i++) {
    Names names;
    if (!collect_names(&names, UCHAR_GENERAL_CATEGORY_MASK, (int32_t)masks[i], true)) die("no name for a category mask");
    fprintf(rs, "0x%x, ", masks[i]);
    if (i) put(&b, ';');
    put_names(&b, &names);
    test_line("General_Category", "gc", names.long_name, names.short_name);
    test_line("General_Category_Mask", "gcm", names.long_name, names.short_name);
    test_line(names.long_name, names.short_name, "", "");
  }
  fprintf(rs, "];\n");
  total_bytes += n * 4;
  write_names("CATEGORY_NAMES", &b);
}

/* Binary properties */

typedef struct {
  int count;
  uint8_t terms[16];
} Base;

/* The number of bytes put_boundaries writes, nearly. */
static size_t cost(const uint64_t *set) {
  size_t n = 0;
  uint64_t carry = 0;
  int32_t previous = 0;
  for (int w = 0; w < WORDS; w++) {
    uint64_t changes = set[w] ^ (set[w] << 1 | carry);
    carry = set[w] >> 63;
    for (; changes; changes &= changes - 1) {
      int32_t c = w * 64 + __builtin_ctzll(changes);
      uint32_t gap = (uint32_t)(c - previous);
      n += gap < 0x80 ? 1 : gap < 0x4000 ? 2 : 3;
      previous = c;
    }
  }
  return n;
}

/*
Looks for general categories and earlier properties whose union and difference come close to the target, one at a time, so that only the difference from them has to be stored.
*/
static void choose_base(Base *base, uint64_t *current, const uint64_t *target, uint64_t *const *terms, const uint8_t *ids, int n) {
  uint64_t *candidate = allocate(WORDS * 8), *delta = allocate(WORDS * 8);
  base->count = 0;
  memset(current, 0, WORDS * 8);
  size_t best = cost(target);
  while (base->count < 16) {
    int chosen = -1, operation = 0;
    for (int i = 0; i < n; i++) {
      for (int subtract = 0; subtract < 2; subtract++) {
        for (int w = 0; w < WORDS; w++) {
          candidate[w] = subtract ? current[w] & ~terms[i][w] : current[w] | terms[i][w];
          delta[w] = candidate[w] ^ target[w];
        }
        size_t c = cost(delta) + 1;
        if (c < best) {
          best = c;
          chosen = i;
          operation = subtract;
        }
      }
    }
    if (chosen < 0) break;
    for (int w = 0; w < WORDS; w++) current[w] = operation ? current[w] & ~terms[chosen][w] : current[w] | terms[chosen][w];
    base->terms[base->count++] = (uint8_t)(ids[chosen] | operation << 7);
  }
  free(candidate);
  free(delta);
}

static void binary_properties(uint64_t **categories) {
  enum { N = UCHAR_BINARY_LIMIT, FIRST_BINARY = 32 };
  if (FIRST_BINARY + N > 128) die("too many binary properties");
  static uint64_t *sets[N];
  for (int p = 0; p < N; p++) {
    UErrorCode error = U_ZERO_ERROR;
    USet *set = uset_cloneAsThawed(u_getBinaryPropertySet((UProperty)p, &error));
    check(error, "u_getBinaryPropertySet");
    uset_removeAllStrings(set);
    sets[p] = allocate(WORDS * 8);
    for (int32_t i = 0; i < uset_getItemCount(set); i++) {
      UChar32 first, last;
      uset_getItem(set, i, &first, &last, NULL, 0, &error);
      check(error, "uset_getItem");
      for (UChar32 c = first; c <= last; c++) set_bit(sets[p], c);
    }
    uset_close(set);
  }

  /* Those that others are often close to come first. Extended_Pictographic is looked up character by character, so it is stored as it is. */
  int order[N], n = 0;
  const int first[] = {UCHAR_EXTENDED_PICTOGRAPHIC, UCHAR_ALPHABETIC, UCHAR_LOWERCASE, UCHAR_UPPERCASE, UCHAR_GRAPHEME_EXTEND, UCHAR_ID_START, UCHAR_ID_CONTINUE};
  bool done[N] = {false};
  for (size_t i = 0; i < sizeof first / sizeof *first; i++) {
    order[n++] = first[i];
    done[first[i]] = true;
  }
  for (int p = 0; p < N; p++) {
    if (!done[p]) order[n++] = p;
  }

  uint64_t *terms[CATEGORIES + N];
  uint8_t ids[CATEGORIES + N];
  int count = 0;
  for (int i = 0; i < CATEGORIES; i++) {
    terms[count] = categories[i];
    ids[count++] = (uint8_t)i;
  }
  uint64_t *current = allocate(WORDS * 8), *delta = allocate(WORDS * 8);
  for (int i = 0; i < N; i++) {
    int p = order[i];
    Base base;
    choose_base(&base, current, sets[p], terms, ids, p == UCHAR_EXTENDED_PICTOGRAPHIC ? 0 : count);
    for (int w = 0; w < WORDS; w++) delta[w] = current[w] ^ sets[p][w];
    Bytes b = {0};
    put(&b, (uint8_t)base.count);
    for (int t = 0; t < base.count; t++) put(&b, base.terms[t]);
    put_boundaries(&b, delta);
    char name[32];
    snprintf(name, sizeof name, "BINARY_%d", p);
    write_bytes(name, &b);
    free(b.data);
    terms[count] = sets[p];
    ids[count++] = (uint8_t)(FIRST_BINARY + p);
  }
  fprintf(rs, "pub(crate) static BINARY: &[&[u8]] = &[");
  for (int p = 0; p < N; p++) fprintf(rs, "BINARY_%d, ", p);
  fprintf(rs, "];\n");
  fprintf(rs, "pub(crate) const EXTENDED_PICTOGRAPHIC: usize = %d;\n", UCHAR_EXTENDED_PICTOGRAPHIC);

  Names yes, no;
  collect_names(&no, UCHAR_ALPHABETIC, 0, true);
  collect_names(&yes, UCHAR_ALPHABETIC, 1, true);
  Bytes b = {0};
  put_names(&b, &no);
  put(&b, ';');
  put_names(&b, &yes);
  write_names("BOOLEAN_NAMES", &b);
  for (int p = 0; p < N; p++) {
    Names names;
    if (!collect_names(&names, (UProperty)p, 0, false)) die("no name for property %d", p);
    test_line(names.long_name, names.short_name, "Yes", "Y");
    test_line(names.long_name, names.short_name, "No", "N");
    test_line(names.long_name, names.short_name, "", "");
  }
}

/* Properties with a value for each character */

static const struct {
  UProperty property;
  const char *table;
} enumerated[] = {
    {UCHAR_BIDI_CLASS, "BIDI_CLASS"},
    {UCHAR_BLOCK, "BLOCK"},
    {UCHAR_CANONICAL_COMBINING_CLASS, "COMBINING_CLASS"},
    {UCHAR_DECOMPOSITION_TYPE, "DECOMPOSITION_TYPE"},
    {UCHAR_EAST_ASIAN_WIDTH, "EAST_ASIAN_WIDTH"},
    {UCHAR_JOINING_GROUP, "JOINING_GROUP"},
    {UCHAR_JOINING_TYPE, "JOINING_TYPE"},
    {UCHAR_LINE_BREAK, "LINE_BREAK"},
    {UCHAR_NUMERIC_TYPE, "NUMERIC_TYPE"},
    {UCHAR_SCRIPT, "SCRIPT"},
    {UCHAR_HANGUL_SYLLABLE_TYPE, "HANGUL_SYLLABLE_TYPE"},
    {UCHAR_NFD_QUICK_CHECK, "NFD_QUICK_CHECK"},
    {UCHAR_NFKD_QUICK_CHECK, "NFKD_QUICK_CHECK"},
    {UCHAR_NFC_QUICK_CHECK, "NFC_QUICK_CHECK"},
    {UCHAR_NFKC_QUICK_CHECK, "NFKC_QUICK_CHECK"},
    {UCHAR_LEAD_CANONICAL_COMBINING_CLASS, "LEAD_COMBINING_CLASS"},
    {UCHAR_TRAIL_CANONICAL_COMBINING_CLASS, "TRAIL_COMBINING_CLASS"},
    {UCHAR_GRAPHEME_CLUSTER_BREAK, "GRAPHEME_BREAK"},
    {UCHAR_SENTENCE_BREAK, "SENTENCE_BREAK"},
    {UCHAR_WORD_BREAK, "WORD_BREAK"},
    {UCHAR_BIDI_PAIRED_BRACKET_TYPE, "PAIRED_BRACKET_TYPE"},
    {UCHAR_INDIC_POSITIONAL_CATEGORY, "INDIC_POSITIONAL_CATEGORY"},
    {UCHAR_INDIC_SYLLABIC_CATEGORY, "INDIC_SYLLABIC_CATEGORY"},
    {UCHAR_VERTICAL_ORIENTATION, "VERTICAL_ORIENTATION"},
    {UCHAR_IDENTIFIER_STATUS, "IDENTIFIER_STATUS"},
    {UCHAR_INDIC_CONJUNCT_BREAK, "INDIC_CONJUNCT_BREAK"},
};

#define ENUMERATED (sizeof enumerated / sizeof *enumerated)

/* The number of the highest value. u_getIntPropertyMaxValue gives 0 for Indic_Conjunct_Break, so the names are counted. */
static int32_t max_value(UProperty property) {
  int32_t max = u_getIntPropertyMaxValue(property);
  for (int32_t v = max + 1; v < 1024; v++) {
    Names names;
    if (collect_names(&names, property, v, true)) max = v;
  }
  return max;
}

static bool is_combining_class(UProperty p) {
  return p == UCHAR_CANONICAL_COMBINING_CLASS || p == UCHAR_LEAD_CANONICAL_COMBINING_CLASS || p == UCHAR_TRAIL_CANONICAL_COMBINING_CLASS;
}

/* A Rust enum of a property's values, named by their long names, in the order of their numbers. */
static void write_enum(const char *name, const char *comment, UProperty property) {
  int32_t max = max_value(property);
  fprintf(rs, "\n/// %s The names are Unicode's.\n#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[non_exhaustive]\n#[allow(missing_docs)]\npub enum %s {\n", comment, name);
  char variants[64][48];
  if (max >= 64) die("too many values for %s", name);
  for (int32_t v = 0; v <= max; v++) {
    Names names;
    collect_names(&names, property, v, true);
    char *to = variants[v];
    for (const char *from = names.long_name; *from;) {
      size_t length = strcspn(from, "_");
      bool capitals = true;
      for (size_t i = 0; i < length; i++) capitals &= from[i] >= 'A' && from[i] <= 'Z';
      for (size_t i = 0; i < length; i++) {
        char c = from[i];
        if (i == 0 && c >= 'a' && c <= 'z') c = (char)(c - 'a' + 'A');
        if (i > 0 && capitals) c = (char)(c - 'A' + 'a');
        *to++ = c;
      }
      from += length + (from[length] == '_');
    }
    *to = 0;
    if (!strcmp(variants[v], "None")) strcpy(variants[v], "Other");
    fprintf(rs, "    %s,\n", variants[v]);
  }
  fprintf(rs, "}\n\nimpl %s {\n    pub(crate) const VALUES: [%s; %d] = [", name, name, max + 1);
  for (int32_t v = 0; v <= max; v++) fprintf(rs, "%s::%s, ", name, variants[v]);
  fprintf(rs, "];\n}\n");
}

static void enumerated_properties(void) {
  for (size_t i = 0; i < ENUMERATED; i++) {
    UProperty property = enumerated[i].property;
    Names property_names;
    if (!collect_names(&property_names, property, 0, false)) die("no name for property %d", property);
    int32_t max = max_value(property);
    Partition *p = partition_new();
    static bool used[1024];
    memset(used, 0, sizeof used);
    for (int32_t c = 0; c < CODE_POINTS; c++) {
      int32_t v = u_getIntPropertyValue(c, property);
      if (v < 0 || v > max) die("value out of range for %s", property_names.long_name);
      p->values[c] = (uint16_t)v;
      used[v] = true;
    }
    bool indexed = property == UCHAR_GRAPHEME_CLUSTER_BREAK || property == UCHAR_WORD_BREAK || property == UCHAR_INDIC_CONJUNCT_BREAK;
    write_partition(enumerated[i].table, p, indexed);
    char name[96];
    snprintf(name, sizeof name, "%s_NAMES", enumerated[i].table);
    /* The three combining class properties have the same names. */
    if (property != UCHAR_LEAD_CANONICAL_COMBINING_CLASS && property != UCHAR_TRAIL_CANONICAL_COMBINING_CLASS) {
      write_value_names(name, property, max);
    }
    for (int32_t v = 0; v <= max; v++) {
      Names names;
      if (collect_names(&names, property, v, true)) {
        test_line(property_names.long_name, property_names.short_name, names.long_name, names.short_name);
        if (property == UCHAR_SCRIPT) test_line(names.long_name, names.short_name, "", "");
      } else if (is_combining_class(property) && used[v]) {
        char number[8];
        snprintf(number, sizeof number, "%d", v);
        test_line(property_names.long_name, property_names.short_name, number, number);
      }
    }
    free(p->values);
  }
  fprintf(rs, "pub(crate) static ENUMERATED: &[(&Partition, &str)] = &[");
  for (size_t i = 0; i < ENUMERATED; i++) {
    UProperty property = enumerated[i].property;
    const char *names = property == UCHAR_LEAD_CANONICAL_COMBINING_CLASS || property == UCHAR_TRAIL_CANONICAL_COMBINING_CLASS ? "COMBINING_CLASS" : enumerated[i].table;
    fprintf(rs, "(&%s, %s_NAMES), ", enumerated[i].table, names);
  }
  fprintf(rs, "];\n");
  total_bytes += ENUMERATED * 12;
  write_enum("GraphemeBreak", "The values of Grapheme_Cluster_Break.", UCHAR_GRAPHEME_CLUSTER_BREAK);
  write_enum("WordBreak", "The values of Word_Break.", UCHAR_WORD_BREAK);
  write_enum("IndicConjunctBreak", "The values of Indic_Conjunct_Break.", UCHAR_INDIC_CONJUNCT_BREAK);
}

/* Age, numeric value, identifier type and script extensions */

static void age(void) {
  uint16_t versions[64];
  int n = 1;
  versions[0] = 0;
  Partition *p = partition_new();
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    UVersionInfo v;
    u_charAge(c, v);
    if (v[2] || v[3]) die("an age with more than two numbers");
    uint16_t version = (uint16_t)(v[0] << 8 | v[1]);
    int i = 0;
    while (i < n && versions[i] != version) i++;
    if (i == n) {
      if (n == 64) die("too many ages");
      versions[n++] = version;
    }
    p->values[c] = (uint16_t)i;
  }
  write_partition("AGE", p, false);
  fprintf(rs, "pub(crate) static AGES: &[(u8, u8)] = &[");
  for (int i = 0; i < n; i++) fprintf(rs, "(%d, %d), ", versions[i] >> 8, versions[i] & 0xff);
  fprintf(rs, "];\n");
  total_bytes += n * 2;
  for (int i = 1; i < n; i++) {
    char version[16];
    snprintf(version, sizeof version, "%d.%d", versions[i] >> 8, versions[i] & 0xff);
    test_line("Age", "age", version, version);
  }
  free(p->values);
}

static void numeric_value(void) {
  static double values[1024];
  int n = 1;
  values[0] = U_NO_NUMERIC_VALUE;
  Partition *p = partition_new();
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    double v = u_getNumericValue(c);
    int i = 0;
    while (i < n && values[i] != v) i++;
    if (i == n) {
      if (n == 1024) die("too many numeric values");
      values[n++] = v;
    }
    p->values[c] = (uint16_t)i;
  }
  write_partition("NUMERIC_VALUE", p, false);
  fprintf(rs, "pub(crate) static NUMBERS: &[f64] = &[");
  for (int i = 0; i < n; i++) fprintf(rs, "%.17e, ", values[i]);
  fprintf(rs, "];\n");
  total_bytes += n * 8;
  for (int i = 0; i < n; i++) {
    char number[40];
    snprintf(number, sizeof number, "%.17g", values[i]);
    test_line("Numeric_Value", "nv", number, number);
  }
  free(p->values);
}

static void identifier_type(void) {
  static uint32_t masks[256];
  int n = 0;
  Partition *p = partition_new();
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    UIdentifierType types[32];
    UErrorCode error = U_ZERO_ERROR;
    int32_t count = u_getIDTypes(c, types, 32, &error);
    check(error, "u_getIDTypes");
    uint32_t mask = 0;
    for (int32_t i = 0; i < count; i++) mask |= (uint32_t)1 << types[i];
    int i = 0;
    while (i < n && masks[i] != mask) i++;
    if (i == n) {
      if (n == 256) die("too many identifier types");
      masks[n++] = mask;
    }
    p->values[c] = (uint16_t)i;
  }
  write_partition("IDENTIFIER_TYPE", p, false);
  fprintf(rs, "pub(crate) static IDENTIFIER_TYPE_MASKS: &[u16] = &[");
  for (int i = 0; i < n; i++) {
    if (masks[i] > 0xffff) die("identifier type mask too large");
    fprintf(rs, "0x%x, ", masks[i]);
  }
  fprintf(rs, "];\n");
  total_bytes += n * 2;
  int32_t max = max_value(UCHAR_IDENTIFIER_TYPE);
  write_value_names("IDENTIFIER_TYPE_NAMES", UCHAR_IDENTIFIER_TYPE, max);
  for (int32_t v = 0; v <= max; v++) {
    Names names;
    if (collect_names(&names, UCHAR_IDENTIFIER_TYPE, v, true)) test_line("Identifier_Type", "ID_Type", names.long_name, names.short_name);
  }
  free(p->values);
}

static void script_extensions(void) {
  static UScriptCode lists[512][32];
  static int lengths[512];
  int n = 1; /* 0 means the script itself */
  Partition *p = partition_new();
  for (int32_t c = 0; c < CODE_POINTS; c++) {
    UScriptCode list[32];
    UErrorCode error = U_ZERO_ERROR;
    int32_t length = uscript_getScriptExtensions(c, list, 32, &error);
    check(error, "uscript_getScriptExtensions");
    if (length == 1 && (int32_t)list[0] == u_getIntPropertyValue(c, UCHAR_SCRIPT)) continue;
    int i = 1;
    while (i < n && !(lengths[i] == length && !memcmp(lists[i], list, sizeof *list * (size_t)length))) i++;
    if (i == n) {
      if (n == 512) die("too many script lists");
      memcpy(lists[n], list, sizeof *list * (size_t)length);
      lengths[n++] = length;
    }
    p->values[c] = (uint16_t)i;
  }
  write_partition("SCRIPT_EXTENSIONS", p, false);
  /* Each list as its length and its scripts. */
  Bytes b = {0};
  for (int i = 1; i < n; i++) {
    put(&b, (uint8_t)lengths[i]);
    for (int j = 0; j < lengths[i]; j++) {
      if (lists[i][j] > 255) die("script number too large");
      put(&b, (uint8_t)lists[i][j]);
    }
  }
  write_bytes("SCRIPT_LISTS", &b);
  int32_t max = max_value(UCHAR_SCRIPT);
  for (int32_t v = 0; v <= max; v++) {
    Names names;
    if (collect_names(&names, UCHAR_SCRIPT, v, true)) test_line("Script_Extensions", "scx", names.long_name, names.short_name);
  }
  free(p->values);
}

/* The names of the properties, a record for each in the order of the Property list. */
static void property_names(void) {
  Bytes b = {0};
  fprintf(rs, "pub(crate) static PROPERTIES: &[Property] = &[");
  UProperty properties[UCHAR_BINARY_LIMIT + ENUMERATED + 8];
  size_t n = 0;
  for (int p = 0; p < UCHAR_BINARY_LIMIT; p++) {
    properties[n] = (UProperty)p;
    fprintf(rs, "Property::Binary(%d), ", p);
    n++;
  }
  for (size_t i = 0; i < ENUMERATED; i++) {
    properties[n] = enumerated[i].property;
    fprintf(rs, "Property::Enumerated(%zu), ", i);
    n++;
  }
  const struct {
    UProperty property;
    const char *kind;
  } others[] = {
      {UCHAR_GENERAL_CATEGORY, "GeneralCategory"},
      {UCHAR_GENERAL_CATEGORY_MASK, "GeneralCategory"},
      {UCHAR_NUMERIC_VALUE, "NumericValue"},
      {UCHAR_AGE, "Age"},
      {UCHAR_SCRIPT_EXTENSIONS, "ScriptExtensions"},
      {UCHAR_IDENTIFIER_TYPE, "IdentifierType"},
  };
  for (size_t i = 0; i < sizeof others / sizeof *others; i++) {
    properties[n++] = others[i].property;
    fprintf(rs, "Property::%s, ", others[i].kind);
  }
  fprintf(rs, "];\n");
  total_bytes += n * 2;
  for (size_t i = 0; i < n; i++) {
    Names names;
    if (!collect_names(&names, properties[i], 0, false)) die("no name for property %d", properties[i]);
    if (i) put(&b, ';');
    put_names(&b, &names);
  }
  write_names("PROPERTY_NAMES", &b);
}

/*
What Apple has for the characters from U+F7F0 to U+F8FF, which are for private use in Unicode. Apple's ICU has properties of its own for them.

Each value is written with the first character that has it, and goes on to the next one. A property that these characters have as U+E000 has it isn't written.
*/
enum { APPLE_FIRST = 0xf7f0, APPLE_LAST = 0xf8ff, PRIVATE = 0xe000 };

static bool is_apples(UProperty property) {
  for (UChar32 c = APPLE_FIRST; c <= APPLE_LAST; c++) {
    if (u_getIntPropertyValue(c, property) != u_getIntPropertyValue(PRIVATE, property)) return true;
  }
  return false;
}

static void write_values(UProperty property) {
  fprintf(rs, "&[");
  int32_t before = -1;
  for (UChar32 c = APPLE_FIRST; c <= APPLE_LAST; c++) {
    int32_t v = u_getIntPropertyValue(c, property);
    if (v == before) continue;
    if (v < 0 || v > 255) die("a value of property %d is too large", property);
    fprintf(rs, "(0x%x, %d), ", c, v);
    before = v;
  }
  fprintf(rs, "]");
}

static void apple(void) {
  fprintf(rs, "// Generated by tools/uregex-tables from the ICU %d of macOS. Do not edit.\n\n"
              "pub(crate) const FIRST: u32 = 0x%x;\npub(crate) const LAST: u32 = 0x%x;\n", U_ICU_VERSION_MAJOR_NUM, APPLE_FIRST, APPLE_LAST);
  fprintf(rs, "// Each pair is a character and the value from there to the next pair. The numbers of properties and values are those of tables.rs.\n"
              "pub(crate) static GENERAL_CATEGORY: &[(u16, u8)] = ");
  write_values(UCHAR_GENERAL_CATEGORY);
  fprintf(rs, ";\npub(crate) static ENUMERATED: &[(u8, &[(u16, u8)])] = &[");
  for (size_t i = 0; i < ENUMERATED; i++) {
    if (!is_apples(enumerated[i].property)) continue;
    fprintf(rs, "(%zu, ", i);
    write_values(enumerated[i].property);
    fprintf(rs, "), ");
  }
  fprintf(rs, "];\npub(crate) static BINARY: &[(u8, &[(u16, u8)])] = &[");
  for (int p = 0; p < UCHAR_BINARY_LIMIT; p++) {
    if (!is_apples((UProperty)p)) continue;
    fprintf(rs, "(%d, ", p);
    write_values((UProperty)p);
    fprintf(rs, "), ");
  }
  fprintf(rs, "];\npub(crate) static NUMERIC_VALUE: &[(u16, f64)] = &[");
  double before = 0;
  for (UChar32 c = APPLE_FIRST; c <= APPLE_LAST; c++) {
    double v = u_getNumericValue(c);
    if (c > APPLE_FIRST && v == before) continue;
    if (v != (int32_t)v) die("U+%04X is a fraction", c);
    fprintf(rs, "(0x%x, %.1f), ", c, v);
    before = v;
  }
  fprintf(rs, "];\n");
  /* what has no table of its own here */
  for (UChar32 c = APPLE_FIRST; c <= APPLE_LAST; c++) {
    UVersionInfo age, plain;
    u_charAge(c, age);
    u_charAge(PRIVATE, plain);
    UErrorCode error = U_ZERO_ERROR;
    UScriptCode script;
    int32_t scripts = uscript_getScriptExtensions(c, &script, 1, &error);
    check(error, "uscript_getScriptExtensions");
    UIdentifierType type, plain_type;
    int32_t types = u_getIDTypes(c, &type, 1, &error), plain_types = u_getIDTypes(PRIVATE, &plain_type, 1, &error);
    check(error, "u_getIDTypes");
    if (memcmp(age, plain, sizeof age) || scripts != 1 || (int32_t)script != u_getIntPropertyValue(c, UCHAR_SCRIPT) || types != 1 || plain_types != 1 || type != plain_type) die("U+%04X has an age, script extensions or an identifier type of its own", c);
    if (u_foldCase(c, U_FOLD_CASE_DEFAULT) != c || u_toupper(c) != c || u_tolower(c) != c) die("U+%04X has case", c);
  }
}

int main(int argc, char **argv) {
  if (argc == 3 && !strcmp(argv[1], "--apple")) {
    UVersionInfo icu;
    u_getVersion(icu);
    if (icu[0] != U_ICU_VERSION_MAJOR_NUM) {
      fprintf(stderr, "macOS has ICU %d and not %d\n", icu[0], U_ICU_VERSION_MAJOR_NUM);
      return 3;
    }
    rs = fopen(argv[2], "w");
    if (!rs) die("cannot write");
    apple();
    if (fclose(rs)) die("cannot write");
    return 0;
  }
  if (argc != 3) die("usage: %s <tables.rs> <properties.tsv>", argv[0]);
  rs = fopen(argv[1], "w");
  tsv = fopen(argv[2], "w");
  if (!rs || !tsv) die("cannot write");

  UVersionInfo unicode;
  u_getUnicodeVersion(unicode);
  fprintf(rs,
          "// Generated by tools/uregex-tables from ICU %d (Unicode %d.%d). Do not edit.\n"
          "// The data is derived from the Unicode Character Database; see LICENSE-UNICODE.\n\n"
          "use super::property::{Partition, Property};\n\n",
          U_ICU_VERSION_MAJOR_NUM, unicode[0], unicode[1]);
  fprintf(tsv, "# Generated by tools/uregex-tables from ICU %d. Do not edit.\n", U_ICU_VERSION_MAJOR_NUM);

  uint64_t *categories[CATEGORIES];
  for (int i = 0; i < CATEGORIES; i++) categories[i] = allocate(WORDS * 8);
  general_category(categories);
  binary_properties(categories);
  enumerated_properties();
  age();
  numeric_value();
  identifier_type();
  script_extensions();
  property_names();
  case_tables();
  special_lines();

  if (fclose(rs) || fclose(tsv)) die("cannot write");
  fprintf(stderr, "tables: %zu bytes of data\n", total_bytes);
  return 0;
}
