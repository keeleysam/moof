package installerjs_test

import (
	"encoding/json"
	"fmt"
	"os"
	"testing"

	"github.com/keeleysam/moof/installerjs"
)

func ExampleCompareVersions() {
	fmt.Println(installerjs.CompareVersions("1.2.10", "1.2.9"))
	// Output: 1 <nil>
}

// The answers of the Mac, one [a, b, result] each.
func TestTheVersionsOfTheSpec(t *testing.T) {
	text, err := os.ReadFile("../spec/installerjs/versions.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases [][3]any
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	if len(cases) == 0 {
		t.Fatal("no cases")
	}
	wrong := 0
	for _, c := range cases {
		a, b, want := c[0].(string), c[1].(string), int(c[2].(float64))
		got, err := installerjs.CompareVersions(a, b)
		if err != nil || got != want {
			t.Errorf("CompareVersions(%q, %q) = %d, %v, want %d", a, b, got, err, want)
			if wrong++; wrong == 20 {
				t.Fatal("that is enough")
			}
		}
	}
}

func TestAVersionThatIsNotText(t *testing.T) {
	if _, err := installerjs.CompareVersions("1\xff", "1"); err == nil {
		t.Error("no error")
	}
}
