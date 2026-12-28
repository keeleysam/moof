#define PERL_NO_GET_CONTEXT
#include "EXTERN.h"
#include "perl.h"
#include "XSUB.h"

#include "moof.h"

/* The answer as a string of bytes. The library's buffer is freed here. */
static SV *answer(pTHX_ uint8_t *text, const size_t *written) {
  SV *sv;
  size_t length = *written;
  if (text == NULL) croak("moof: a bug in the library stopped the call");
  sv = newSVpvn((const char *)text, length);
  moof_free(text, length);
  return sv;
}

MODULE = Moof  PACKAGE = Moof::Native

PROTOTYPES: DISABLE

SV *
call_json(SV *op, SV *request)
  PREINIT:
    STRLEN op_length, request_length;
    size_t length = 0;
    const char *op_text, *text;
  CODE:
    op_text = SvPVbyte(op, op_length);
    text = SvPVbyte(request, request_length);
    RETVAL = answer(aTHX_ moof_call_json((const uint8_t *)op_text, op_length, (const uint8_t *)text, request_length, &length), &length);
  OUTPUT:
    RETVAL

SV *
parse_json(SV *request)
  ALIAS:
    evaluate_json = 1
  PREINIT:
    STRLEN request_length;
    size_t length = 0;
    const char *text;
  CODE:
    text = SvPVbyte(request, request_length);
    RETVAL = answer(aTHX_ (ix ? moof_evaluate_json : moof_parse_json)((const uint8_t *)text, request_length, &length), &length);
  OUTPUT:
    RETVAL

SV *
releases_json()
  PREINIT:
    size_t length = 0;
  CODE:
    RETVAL = answer(aTHX_ moof_releases_json(&length), &length);
  OUTPUT:
    RETVAL
