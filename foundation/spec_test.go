package foundation

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"maps"
	"os"
	"slices"
	"testing"
)

// A question of one of the files of recorded answers, with what the Mac says to it.
type question struct {
	Op       string          `json:"op"`
	Request  json.RawMessage `json:"request"`
	Response json.RawMessage `json:"response"`
	Error    string          `json:"error"`
}

type questionRequest struct {
	Pattern         string                     `json:"pattern"`
	Options         NSRegularExpressionOptions `json:"options"`
	String          string                     `json:"string"`
	MatchingOptions NSMatchingOptions          `json:"matchingOptions"`
	Range           *[2]int                    `json:"range"`
	Limit           int                        `json:"limit"`
	Template        any                        `json:"template"`
	Match           []int                      `json:"match"`
	Offset          int                        `json:"offset"`
	A               string                     `json:"a"`
	B               string                     `json:"b"`
}

type questionResponse struct {
	Count   int            `json:"count"`
	Groups  int            `json:"groups"`
	Names   map[string]int `json:"names"`
	Matches [][]int        `json:"matches"`
	String  string         `json:"string"`
	Result  int            `json:"result"`
}

/*
Every question of the two files of recorded answers is asked through the public functions.

A Go string can't hold half of a surrogate pair. A question with one in it can't be asked, and an answer with one in it is an error. Both are counted, and the counts are fixed here, so that no question is left out without being seen.
*/
func TestTheRecordedQuestions(t *testing.T) {
	for name, want := range map[string]struct{ asked, unaskable, unanswerable int }{
		"regular-expressions.ndjson": {asked: 593, unaskable: 35, unanswerable: 5},
		"string-comparisons.ndjson":  {asked: 503, unaskable: 17},
	} {
		t.Run(name, func(t *testing.T) {
			file, err := os.Open("../spec/foundation/" + name)
			if err != nil {
				t.Fatal(err)
			}
			defer file.Close()
			asked, unaskable, unanswerable, wrong := 0, 0, 0, 0
			lines := bufio.NewScanner(file)
			lines.Buffer(nil, 16<<20)
			for lines.Scan() {
				var q question
				if err := json.Unmarshal(lines.Bytes(), &q); err != nil {
					t.Fatal(err)
				}
				switch {
				case halfPair(q.Request):
					unaskable++
					continue
				case halfPair(q.Response):
					if _, err := askQuestion(t, q); !errors.Is(err, ErrStringHalfPair) {
						t.Errorf("%s %s: no ErrStringHalfPair for an answer with half of a surrogate pair", q.Op, q.Request)
					}
					unanswerable++
					continue
				}
				asked++
				got, err := askQuestion(t, q)
				var failed *Error
				switch {
				case q.Error != "" && errors.As(err, &failed) && failed.Code == q.Error:
					continue
				case q.Error == "" && err == nil:
					var want questionResponse
					decoder := json.NewDecoder(bytes.NewReader(q.Response))
					if err := decoder.Decode(&want); err != nil {
						t.Fatal(err)
					}
					if sameAnswer(q.Op, got, want) {
						continue
					}
				}
				t.Errorf("%s %s = %+v, %v, want %s%s", q.Op, q.Request, got, err, q.Response, q.Error)
				if wrong++; wrong == 20 {
					t.Fatal("that is enough")
				}
			}
			if err := lines.Err(); err != nil {
				t.Fatal(err)
			}
			if asked != want.asked || unaskable != want.unaskable || unanswerable != want.unanswerable {
				t.Errorf("asked %d, unaskable %d, unanswerable %d, want %d, %d and %d", asked, unaskable, unanswerable, want.asked, want.unaskable, want.unanswerable)
			}
		})
	}
}

func sameAnswer(op string, got, want questionResponse) bool {
	switch op {
	case "regex_info":
		return got.Groups == want.Groups && maps.Equal(got.Names, want.Names)
	case "regex_matches":
		return slices.EqualFunc(got.Matches, want.Matches, slices.Equal[[]int])
	case "regex_count":
		return got.Count == want.Count
	case "regex_replace":
		return got.String == want.String && got.Count == want.Count
	case "string_compare":
		return got.Result == want.Result
	default:
		return got.String == want.String
	}
}

// askQuestion asks q in the way that a program would.
func askQuestion(t *testing.T, q question) (got questionResponse, err error) {
	var r questionRequest
	if err := json.Unmarshal(q.Request, &r); err != nil {
		t.Fatal(err)
	}
	var within []StringOption
	if r.Range != nil {
		within = []StringOption{InRange(NSRange{Location: r.Range[0], Length: r.Range[1]})}
	}
	switch q.Op {
	case "string_compare":
		result, err := Compare(r.A, r.B, NSStringCompareOptions(r.Options), within...)
		got.Result = int(result)
		return got, err
	case "regex_escape":
		if r.Template == true {
			got.String, err = EscapedTemplateForString(r.String)
		} else {
			got.String, err = EscapedPatternForString(r.String)
		}
		return got, err
	}
	re, err := RegularExpressionWithPattern(r.Pattern, r.Options)
	if err != nil {
		return got, err
	}
	template, _ := r.Template.(string)
	switch q.Op {
	case "regex_info":
		got.Groups, got.Names = re.NumberOfCaptureGroups(), re.names
	case "regex_count":
		got.Count, err = re.NumberOfMatchesInString(r.String, r.MatchingOptions, within...)
	case "regex_matches":
		var matches []*NSTextCheckingResult
		switch r.Limit {
		case 0:
			matches, err = re.MatchesInString(r.String, r.MatchingOptions, within...)
		case 1:
			var match *NSTextCheckingResult
			if match, err = re.FirstMatchInString(r.String, r.MatchingOptions, within...); match != nil {
				matches = []*NSTextCheckingResult{match}
			}
		default:
			t.Fatalf("no method has a limit of %d", r.Limit)
		}
		for _, match := range matches {
			got.Matches = append(got.Matches, match.ranges)
		}
	case "regex_replace":
		if got.String, err = re.StringByReplacingMatchesInString(r.String, r.MatchingOptions, template, within...); err == nil {
			got.Count, err = re.NumberOfMatchesInString(r.String, r.MatchingOptions, within...)
		}
	case "regex_replacement":
		got.String, err = re.ReplacementStringForResult(&NSTextCheckingResult{ranges: r.Match}, r.String, r.Offset, template)
	default:
		t.Fatalf("no such op %q", q.Op)
	}
	return got, err
}
