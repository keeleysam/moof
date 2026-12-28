package foundation

import (
	"bufio"
	"context"
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"testing"
)

type fixture struct {
	ID       string `json:"id"`
	Call     string `json:"call"`
	Request  string `json:"request"`
	Response string `json:"response"`
}

func TestFixtures(t *testing.T) {
	files, err := filepath.Glob(filepath.Join("..", "spec", "foundation", "nspredicate", "fixtures", "*.ndjson"))
	if err != nil || len(files) == 0 {
		t.Fatalf("no fixture files: %v", err)
	}
	e := testEngine(t)
	ctx := context.Background()
	total := 0
	calls := map[string]int{}
	for _, file := range files {
		file := file
		t.Run(filepath.Base(file), func(t *testing.T) {
			f, err := os.Open(file)
			if err != nil {
				t.Fatal(err)
			}
			defer f.Close()
			r := bufio.NewReaderSize(f, 1<<20)
			for {
				line, err := r.ReadBytes('\n')
				if len(line) > 1 {
					var fx fixture
					if jerr := json.Unmarshal(line, &fx); jerr != nil {
						t.Fatal(jerr)
					}
					var got []byte
					var cerr error
					switch fx.Call {
					case "parse":
						got, cerr = e.ParsePredicateJSON(ctx, []byte(fx.Request))
					case "evaluate":
						got, cerr = e.EvaluatePredicateJSON(ctx, []byte(fx.Request))
					case "call":
						var c struct{ Op, Request string }
						if jerr := json.Unmarshal([]byte(fx.Request), &c); jerr != nil {
							t.Fatal(jerr)
						}
						got, cerr = e.CallJSON(ctx, c.Op, []byte(c.Request))
					case "releases":
						got, cerr = e.ReleasesJSON(ctx)
					default:
						t.Fatalf("%s: unknown call %q", fx.ID, fx.Call)
					}
					if cerr != nil {
						t.Fatalf("%s: %v", fx.ID, cerr)
					}
					if string(got) != fx.Response {
						t.Fatalf("%s: got %s want %s", fx.ID, got, fx.Response)
					}
					total++
					calls[fx.Call]++
				}
				if err == io.EOF {
					break
				}
				if err != nil {
					t.Fatal(err)
				}
			}
		})
	}
	if total <= 23000 {
		t.Errorf("only %d fixtures", total)
	}
	for _, call := range []string{"parse", "evaluate", "call", "releases"} {
		if calls[call] == 0 {
			t.Errorf("no fixture calls %q", call)
		}
	}
	t.Logf("%d fixtures", total)
}
