package foundation

import "testing"

func TestHalfOfASurrogatePairIsSeen(t *testing.T) {
	for text, want := range map[string]bool{
		`{"string":"abc"}`:           false,
		`{"string":"\ud83d\ude00"}`:  false,
		`{"string":"\\ud800"}`:       false,
		`{"string":"\u00e9\n\\"}`:    false,
		`{"string":"\ud800"}`:        true,
		`{"string":"\udc00"}`:        true,
		`{"string":"\ud800x\udc00"}`: true,
		`{"string":"\ud800\ud800"}`:  true,
		`{"string":"\ud800\n"}`:      true,
		`{"string":"\\\udc00"}`:      true,
	} {
		if got := halfPair([]byte(text)); got != want {
			t.Errorf("%s: %v", text, got)
		}
	}
}
