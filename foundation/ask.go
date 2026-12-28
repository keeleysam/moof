package foundation

import (
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf8"
)

// valid is nil for a string that can be sent to the module in a request that encoding/json writes. The name says which input it is.
func valid(name, s string) error {
	if !utf8.ValidString(s) {
		return fmt.Errorf("foundation: %s is not valid UTF-8", name)
	}
	return nil
}

// ask makes the call op with a request that encoding/json writes, and reads the response into response. The strings in the request must be valid UTF-8, which valid says.
func (e *Engine) ask(ctx context.Context, op string, request, response any) error {
	// HTML's escapes would only make the request longer: a < is six bytes with them
	var text strings.Builder
	encoder := json.NewEncoder(&text)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(request); err != nil {
		return fmt.Errorf("foundation: %w", err)
	}
	out, err := e.pool.Call(ctx, caller, "call", op, text.String())
	if err != nil {
		return err
	}
	var failed struct {
		Error *Error `json:"error"`
	}
	if err := unmarshal(out, &failed); err != nil {
		return err
	}
	if failed.Error != nil {
		return failure(failed.Error)
	}
	// encoding/json would read it as U+FFFD, which is another string
	if halfPair(out) {
		return &Error{Code: CodeStringHalfPair, Message: "the answer has half of a surrogate pair, which a string here can't have, because the range begins or ends within one", Phase: "foundation"}
	}
	return unmarshal(out, response)
}

// halfPair is whether a string of the JSON text has an escape for one half of a surrogate pair without the other.
func halfPair(text []byte) bool {
	high := -1 // where an escape of a first half ended
	for i := 0; i+1 < len(text); i++ {
		if text[i] != '\\' {
			continue
		}
		if text[i+1] != 'u' || i+6 > len(text) {
			i++ // the escaped character, which can be a backslash
			continue
		}
		unit, err := strconv.ParseUint(string(text[i+2:i+6]), 16, 16)
		if err != nil {
			return false
		}
		first := unit >= 0xd800 && unit < 0xdc00
		second := unit >= 0xdc00 && unit < 0xe000
		switch {
		case high == i && !second, high >= 0 && high != i, second && high != i:
			return true
		}
		high = -1
		if first {
			high = i + 6
		}
		i += 5
	}
	return high >= 0
}
