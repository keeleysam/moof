package foundation

import (
	"math/rand/v2"
	"strings"
	"testing"
	"unicode/utf16"
)

// Every unit of every string is where the standard library has it.
func TestPositionsInBytes(t *testing.T) {
	characters := []string{"a", "é", "e\u0301", "€", "😀", "👨‍👩‍👧"}
	random := rand.New(rand.NewPCG(1, 2))
	for range 500 {
		var b strings.Builder
		for range random.IntN(120) {
			b.WriteString(characters[random.IntN(len(characters))])
		}
		s := b.String()
		p := &positions{s: s}
		want := map[int]int{}
		unit := 0
		for i, r := range s {
			want[unit] = i
			unit += utf16.RuneLen(r)
		}
		want[unit] = len(s)
		for u := -1; u <= unit+every+1; u++ {
			got, ok := p.byteAt(u)
			at, whole := want[u]
			if ok != whole || whole && got != at {
				t.Fatalf("unit %d of %q: %d, %v, want %d, %v", u, s, got, ok, at, whole)
			}
		}
		if p.passes != 1 {
			t.Fatalf("%q was gone through %d times", s, p.passes)
		}
	}
}
