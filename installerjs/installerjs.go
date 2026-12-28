// Package installerjs has system.compareVersions of Installer JS, the JavaScript in a distribution package of macOS.
package installerjs

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"unicode/utf8"

	"github.com/keeleysam/moof/internal/core"
)

var caller = &core.Caller{
	Name:        "installerjs",
	ErrClosed:   errors.New("installerjs: the engine is closed"),
	ErrTrapped:  errors.New("installerjs: the module trapped"),
	ErrTooLarge: errors.New("installerjs: the versions are too large"),
}

/*
CompareVersions compares two version strings as system.compareVersions does, and is -1 if a comes before b, 0 if they are the same and 1 if a comes after b. The rules are not those of NSNumericSearch: docs/comparing-strings.md shows some of the differences.

The error is for a string that isn't valid UTF-8, and for a WebAssembly module that can't be run.
*/
func CompareVersions(a, b string) (int, error) {
	if !utf8.ValidString(a) || !utf8.ValidString(b) {
		return 0, errors.New("installerjs: a version is not valid UTF-8")
	}
	// HTML's escapes would only make the request longer: a < is six bytes with them
	var request strings.Builder
	encoder := json.NewEncoder(&request)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(struct {
		A string `json:"a"`
		B string `json:"b"`
	}{a, b}); err != nil {
		return 0, fmt.Errorf("installerjs: %w", err)
	}
	pool, err := core.Shared(caller)
	if err != nil {
		return 0, err
	}
	out, err := pool.Call(context.Background(), caller, "call", "installerjs_compare_versions", request.String())
	if err != nil {
		return 0, err
	}
	var response struct {
		Result *int `json:"result"`
		Error  *struct {
			Code    string `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(out, &response); err != nil {
		return 0, fmt.Errorf("installerjs: %w", err)
	}
	if response.Error != nil {
		return 0, fmt.Errorf("installerjs: %s: %s", response.Error.Code, response.Error.Message)
	}
	if response.Result == nil {
		return 0, errors.New("installerjs: the answer has no result")
	}
	return *response.Result, nil
}
