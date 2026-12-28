package foundation

import (
	"math/rand/v2"
	"strconv"
	"strings"
)

/*
Seed is a seed for the Random field of EvalOptions and PredicateOptions, as in EvalOptions{Random: foundation.Seed(42)}. With the same seed, random() and randomn: give the same numbers each time.
*/
func Seed(seed uint64) *uint64 { return &seed }

/*
seeding is the seed of random() and randomn: for one call of the API.

The module has no source of random numbers, so it needs a seed from here. Sending one with each evaluation would make every short one slower, so without a seed from the caller none is sent until it is wanted: where the predicate has asked before, or once the answer asks, after which the request is made again.
*/
type seeding struct {
	seed uint64
	set  bool
}

func seedFrom(given *uint64) seeding {
	if given == nil {
		return seeding{}
	}
	return seeding{seed: *given, set: true}
}

// need makes a new seed if there is none.
func (s *seeding) need() {
	if !s.set {
		s.seed, s.set = rand.Uint64(), true
	}
}

// member is the member of a request with the seed, or nothing if there is none. In a batch each item's seed is the call's plus its place, so a part of one is sent that of its first item.
func (s *seeding) member(before int) string {
	if !s.set {
		return ""
	}
	return `,"random":"` + strconv.FormatUint(s.seed+uint64(before), 10) + `"`
}

// unseeded is whether the library had no seed for random() or randomn:.
func unseeded(err *Error) bool { return err != nil && err.Code == CodeRandomNotSupplied }

// saysRandom is whether the text has "random" in it, in any case. It allocates nothing.
func saysRandom(text string) bool {
	const word = "random"
	for i := 0; i+len(word) <= len(text); i++ {
		if text[i]|0x20 == word[0] && strings.EqualFold(text[i:i+len(word)], word) {
			return true
		}
	}
	return false
}
