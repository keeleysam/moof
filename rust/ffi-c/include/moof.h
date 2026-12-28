/*
NSPredicate formats, parsed and evaluated as a chosen macOS release does.

Every function takes and gives JSON text in UTF-8, as spec/foundation/wire.md describes. A text goes in as a pointer and a length in bytes, needs no NUL at its end, and only has to stay as it is during the call. It may be NULL where its length is 0.

An answer is a buffer the caller owns: give it back to moof_free with the length the call wrote. It has no NUL at its end. A request that can't be read, a format that doesn't parse and a predicate that raises are answers too, with an error in them. The answer is NULL only where a bug stopped the call, and then no length is written.

Any thread can call any of these at any time.
*/
#ifndef MOOF_H
#define MOOF_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Whether a format parses. */
uint8_t *moof_parse_json(const uint8_t *request, size_t request_length, size_t *length);

/* Parses a format and evaluates it once. */
uint8_t *moof_evaluate_json(const uint8_t *request, size_t request_length, size_t *length);

/* A call on compiled predicates: op is its name, such as "compile" or "evaluate". */
uint8_t *moof_call_json(const uint8_t *op, size_t op_length, const uint8_t *request, size_t request_length, size_t *length);

/* The macOS releases a predicate can behave as. */
uint8_t *moof_releases_json(size_t *length);

/* Frees an answer, given the length that came with it. NULL is allowed. */
void moof_free(uint8_t *answer, size_t length);

#ifdef __cplusplus
}
#endif

#endif
