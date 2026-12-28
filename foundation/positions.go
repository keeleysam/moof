package foundation

import (
	"sync"
	"unicode/utf8"
)

// every is how many UTF-16 units there are between two marks.
const every = 32

/*
positions turns positions in UTF-16 units into positions in bytes, for one string. It goes through the string once, when it is first asked, and keeps a mark every few units, so that a later question only reads from the mark before it. The results of one call share one.
*/
type positions struct {
	s    string
	once sync.Once
	// marks[i] is the last character that starts at or before unit i*every.
	marks []mark
	// passes counts how often the string was gone through, for a test.
	passes int
}

type mark struct{ unit, byte int }

func width(r rune) int {
	if r >= 0x10000 {
		return 2
	}
	return 1
}

func (p *positions) mark() {
	p.passes++
	unit := 0
	for i, r := range p.s {
		// a boundary at the second half of a pair gets the mark of the pair
		for len(p.marks)*every < unit+width(r) {
			p.marks = append(p.marks, mark{unit, i})
		}
		unit += width(r)
	}
	if len(p.marks)*every <= unit {
		p.marks = append(p.marks, mark{unit, len(p.s)})
	}
}

// byteAt is the position in bytes of the character that starts at a unit. It is false for a unit inside of a surrogate pair or outside of the string.
func (p *positions) byteAt(unit int) (int, bool) {
	p.once.Do(p.mark)
	if unit < 0 || unit/every >= len(p.marks) {
		return 0, false
	}
	at := p.marks[unit/every]
	for at.unit < unit && at.byte < len(p.s) {
		r, size := utf8.DecodeRuneInString(p.s[at.byte:])
		at = mark{at.unit + width(r), at.byte + size}
	}
	return at.byte, at.unit == unit
}
