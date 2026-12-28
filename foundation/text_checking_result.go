package foundation

import (
	"fmt"
)

// NSTextCheckingResult is one match of a regular expression.
type NSTextCheckingResult struct {
	// ranges has a location and a length for the match and then for each group, with -1 as the location of a group that took no part.
	ranges []int
	names  map[string]int
	// positions is for the string that was matched.
	positions *positions
}

// Range is range, that of the whole match.
func (m *NSTextCheckingResult) Range() NSRange { return m.RangeAtIndex(0) }

// NumberOfRanges is numberOfRanges: one for the whole match and one for each group.
func (m *NSTextCheckingResult) NumberOfRanges() int { return len(m.ranges) / 2 }

// RangeAtIndex is rangeAtIndex:, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part. It panics for an index that there is no range for, where Apple's raises an exception.
func (m *NSTextCheckingResult) RangeAtIndex(index int) NSRange {
	if index < 0 || index >= m.NumberOfRanges() {
		panic(fmt.Sprintf("foundation: RangeAtIndex(%d) of a result with %d ranges", index, m.NumberOfRanges()))
	}
	location, length := m.ranges[2*index], m.ranges[2*index+1]
	if location < 0 {
		location = NSNotFound
	}
	return NSRange{Location: location, Length: length}
}

// RangeWithName is rangeWithName:, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part.
func (m *NSTextCheckingResult) RangeWithName(name string) NSRange {
	index, ok := m.names[name]
	if !ok {
		return NSRange{Location: NSNotFound}
	}
	return m.RangeAtIndex(index)
}

/*
Span is where a group is in the string that was matched, in bytes, so that s[start:end] is its text. Group 0 is the whole match. It is an extra, which Apple's doesn't have.

It is false for a group that took no part, for an index that there is no group for, and for a range that starts or ends in the middle of a character, which a range that was given to the match can lead to.
*/
func (m *NSTextCheckingResult) Span(group int) (start, end int, ok bool) {
	if group < 0 || group >= m.NumberOfRanges() || m.ranges[2*group] < 0 {
		return 0, 0, false
	}
	location, length := m.ranges[2*group], m.ranges[2*group+1]
	start, first := m.positions.byteAt(location)
	end, last := m.positions.byteAt(location + length)
	if !first || !last {
		return 0, 0, false
	}
	return start, end, true
}

// Text is the text of a group in the string that was matched, and false where Span is. It is an extra, which Apple's doesn't have.
func (m *NSTextCheckingResult) Text(group int) (string, bool) {
	start, end, ok := m.Span(group)
	if !ok {
		return "", false
	}
	return m.positions.s[start:end], true
}

// SpanWithName is Span of the group with that name. It is false for a name that no group has, where RangeWithName's location is NSNotFound.
func (m *NSTextCheckingResult) SpanWithName(name string) (start, end int, ok bool) {
	index, ok := m.names[name]
	if !ok {
		return 0, 0, false
	}
	return m.Span(index)
}

// TextWithName is Text of the group with that name, and false where SpanWithName is.
func (m *NSTextCheckingResult) TextWithName(name string) (string, bool) {
	index, ok := m.names[name]
	if !ok {
		return "", false
	}
	return m.Text(index)
}
