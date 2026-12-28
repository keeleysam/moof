/* Calls every function of moof.h. It builds as C and as C++ (tools/check-all.sh --only c). */
#include "moof.h"

#include <stdio.h>
#include <string.h>

static int failures = 0;

/* check compares an answer with want, or where part is 1 looks for want in it, and frees the answer. */
static void check(const char *what, uint8_t *answer, size_t length, const char *want, int part) {
  size_t n = strlen(want), i;
  int found = 0;
  if (answer != NULL && !part) {
    found = length == n && memcmp(answer, want, n) == 0;
  }
  for (i = 0; answer != NULL && part && !found && i + n <= length; i++) {
    found = memcmp(answer + i, want, n) == 0;
  }
  if (!found) {
    printf("FAIL %s: want %s, got %.*s\n", what, want, answer ? (int)length : 4, answer ? (const char *)answer : "NULL");
    failures++;
  }
  moof_free(answer, length);
}

static const uint8_t *text(const char *s) {
  return (const uint8_t *)s;
}

int main(void) {
  const char *good = "{\"format\":\"a == 1\",\"object\":{\"dictionary\":{\"a\":1}}}";
  const char *bad = "{\"format\":\"a ==\"}";
  size_t length = 0;
  uint8_t *answer;

  answer = moof_parse_json(text(good), strlen(good), &length);
  check("parse", answer, length, "{\"ok\":true,\"warnings\":[]}", 0);
  answer = moof_parse_json(text(bad), strlen(bad), &length);
  check("parse an error", answer, length, "\"expected-value\"", 1);
  answer = moof_evaluate_json(text(good), strlen(good), &length);
  check("evaluate", answer, length, "{\"result\":true,", 1);
  answer = moof_call_json(text("compile"), 7, text(good), strlen(good), &length);
  check("call", answer, length, "{\"compiled\":\"{", 1);
  answer = moof_releases_json(&length);
  check("releases", answer, length, "\"macos\":\"10.4.11\"", 1);
  answer = moof_evaluate_json(NULL, 0, &length);
  check("an empty text", answer, length, "\"request-invalid\"", 1);
  answer = moof_evaluate_json(text("\xff"), 1, &length);
  check("a text that isn't UTF-8", answer, length, "\"request-invalid\"", 1);
  moof_free(NULL, 0);
  return failures != 0;
}
