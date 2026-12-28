package core

import (
	"os/exec"
	"slices"
	"strings"
	"testing"
)

// A program that imports one of the packages has none of the code of the others in it.
func TestThePackagesDoNotImportEachOther(t *testing.T) {
	const module = "github.com/keeleysam/moof/"
	for name, imports := range map[string][]string{
		"foundation":  {"foundation", "internal/core", "internal/core/module"},
		"installerjs": {"installerjs", "internal/core", "internal/core/module"},
	} {
		out, err := exec.Command("go", "list", "-deps", module+name).Output()
		if err != nil {
			t.Fatal(name, err)
		}
		var ours []string
		for line := range strings.Lines(string(out)) {
			if rest, ok := strings.CutPrefix(strings.TrimSpace(line), module); ok {
				ours = append(ours, rest)
			}
		}
		slices.Sort(ours)
		if !slices.Equal(ours, imports) {
			t.Errorf("%s imports %v, want %v", name, ours, imports)
		}
	}
}
