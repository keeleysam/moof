package foundation

import (
	"bytes"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"math"
	"reflect"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"
)

// KeyPath marks an argument as the key path of a %K placeholder rather than a value.
type KeyPath string

// maxDepth is how many levels of arrays and dictionaries a value may nest below the top, as in the Java and Python bindings. It stops a cyclic value, which would otherwise recurse until the Go stack overflows and the process dies.
const maxDepth = 1000

// NSSet is a set, Apple's NSSet, as Go has none. The items are in any order and one that is there twice counts once. A set that an evaluation gives back has them in the library's order, without duplicates. A constant of an expression that you made keeps them as you gave them, also one that is there twice. Compare two with Equal.
type NSSet []any

/*
Equal is whether each set has the items of the other, in any order. It is false if either has a value that can't be written.

It follows the rule for constants, which goes by their types, so 1 and 1.0 are two different items. It isn't isEqualToSet:, which has them as equal: to compare by Apple's rule, use == in a predicate.
*/
func (s NSSet) Equal(other NSSet) bool {
	a, errA := ExpressionForConstantValue(s)
	b, errB := ExpressionForConstantValue(other)
	return errA == nil && errB == nil && a.Equal(b)
}

// encode writes v as spec/foundation/wire.md's JSON encoding of a value. Integers are bare JSON numbers, everything else that needs a tag is tagged. The package comment lists the types.
func encode(b *strings.Builder, v any) error {
	return encodeAt(b, v, 0)
}

func encodeAt(b *strings.Builder, v any, depth int) error {
	if depth > maxDepth {
		return valueErrorf("value is nested more than %d levels deep (is it cyclic?)", maxDepth)
	}
	switch x := v.(type) {
	case nil:
		b.WriteString("null")
	case bool:
		b.WriteString(strconv.FormatBool(x))
	case int:
		b.WriteString(strconv.FormatInt(int64(x), 10))
	case int8:
		b.WriteString(strconv.FormatInt(int64(x), 10))
	case int16:
		b.WriteString(strconv.FormatInt(int64(x), 10))
	case int32:
		b.WriteString(strconv.FormatInt(int64(x), 10))
	case int64:
		b.WriteString(strconv.FormatInt(x, 10))
	case uint:
		return encodeUnsigned(b, uint64(x))
	case uint8:
		return encodeUnsigned(b, uint64(x))
	case uint16:
		return encodeUnsigned(b, uint64(x))
	case uint32:
		return encodeUnsigned(b, uint64(x))
	case uint64:
		return encodeUnsigned(b, x)
	case uintptr:
		return encodeUnsigned(b, uint64(x))
	case float32:
		writeReal(b, float64(x))
	case float64:
		writeReal(b, x)
	case string:
		return writeString(b, x)
	case time.Time:
		return writeDate(b, x)
	case []byte:
		b.WriteString(`{"data":"`)
		b.WriteString(base64.StdEncoding.EncodeToString(x))
		b.WriteString(`"}`)
	case []any:
		b.WriteByte('[')
		for i, e := range x {
			if i > 0 {
				b.WriteByte(',')
			}
			if err := encodeAt(b, e, depth+1); err != nil {
				return within(atIndex(i), err)
			}
		}
		b.WriteByte(']')
	case NSSet:
		b.WriteString(`{"set":[`)
		for i, e := range x {
			if i > 0 {
				b.WriteByte(',')
			}
			if err := encodeAt(b, e, depth+1); err != nil {
				return atSet(err)
			}
		}
		b.WriteString(`]}`)
	case map[string]any:
		return encodeDictionary(b, x, depth)
	case json.Number:
		return encodeNumber(b, x)
	case json.RawMessage:
		return encodeRaw(b, x, depth)
	case KeyPath:
		return valueErrorf("a KeyPath can only be an argument")
	default:
		return encodeReflected(b, reflect.ValueOf(v), depth)
	}
	return nil
}

func encodeDictionary(b *strings.Builder, m map[string]any, depth int) error {
	// The wrapper means a key named like a tag is just a key.
	b.WriteString(`{"dictionary":`)
	if err := writeMembers(b, m, depth); err != nil {
		return err
	}
	b.WriteByte('}')
	return nil
}

// writeMembers writes a JSON object of encoded values. Keys sort by their UTF-8 bytes, which is what slices.Sort does.
func writeMembers(b *strings.Builder, m map[string]any, depth int) error {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	slices.Sort(keys)
	b.WriteByte('{')
	for i, k := range keys {
		if i > 0 {
			b.WriteByte(',')
		}
		if err := writeString(b, k); err != nil {
			return within(atKey(k), err)
		}
		b.WriteByte(':')
		if err := encodeAt(b, m[k], depth+1); err != nil {
			return within(atKey(k), err)
		}
	}
	b.WriteByte('}')
	return nil
}

func encodeNumber(b *strings.Builder, n json.Number) error {
	text := string(n)
	// json.Valid allows space around the number, and the first character tells it from another kind of value.
	if !json.Valid([]byte(text)) || strings.TrimSpace(text) != text || !strings.ContainsRune("-0123456789", rune(text[0])) {
		return valueErrorf("json.Number %q is not a JSON number", text)
	}
	if !strings.ContainsAny(text, ".eE") {
		if i, err := strconv.ParseInt(text, 10, 64); err == nil {
			b.WriteString(strconv.FormatInt(i, 10))
			return nil
		}
	}
	f, err := strconv.ParseFloat(text, 64)
	if err != nil {
		return valueErrorf("json.Number %s is outside the range of a float64", text)
	}
	writeReal(b, f)
	return nil
}

func encodeRaw(b *strings.Builder, raw json.RawMessage, depth int) error {
	if raw == nil {
		b.WriteString("null")
		return nil
	}
	if !json.Valid(raw) || !utf8.Valid(raw) {
		return valueErrorf("json.RawMessage is not valid JSON")
	}
	v, err := decodeJSON(raw)
	if err != nil {
		return valueErrorf("json.RawMessage can't be read: %v", err)
	}
	return encodeAt(b, v, depth)
}

// decodeJSON reads JSON with its numbers as they are written.
func decodeJSON(data []byte) (any, error) {
	d := json.NewDecoder(bytes.NewReader(data))
	d.UseNumber()
	var v any
	err := d.Decode(&v)
	return v, err
}

// encodeReflected takes the types that encodeAt doesn't name: named types, typed maps and slices, and pointers. Their items go back to encodeAt.
func encodeReflected(b *strings.Builder, v reflect.Value, depth int) error {
	switch v.Kind() {
	case reflect.Bool:
		return encodeAt(b, v.Bool(), depth)
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		return encodeAt(b, v.Int(), depth)
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64, reflect.Uintptr:
		return encodeAt(b, v.Uint(), depth)
	case reflect.Float32, reflect.Float64:
		return encodeAt(b, v.Float(), depth)
	case reflect.String:
		return encodeAt(b, v.String(), depth)
	case reflect.Pointer:
		if v.IsNil() {
			b.WriteString("null")
			return nil
		}
		// A pointer counts as a level because a type can point to itself.
		return encodeAt(b, v.Elem().Interface(), depth+1)
	case reflect.Slice:
		if v.Type().Elem().Kind() == reflect.Uint8 {
			return encodeAt(b, v.Bytes(), depth)
		}
		b.WriteByte('[')
		for i := range v.Len() {
			if i > 0 {
				b.WriteByte(',')
			}
			if err := encodeAt(b, v.Index(i).Interface(), depth+1); err != nil {
				return within(atIndex(i), err)
			}
		}
		b.WriteByte(']')
		return nil
	case reflect.Map:
		// a map used as a set, such as map[string]struct{}
		if elem := v.Type().Elem(); elem.Kind() == reflect.Struct && elem.NumField() == 0 {
			return encodeMapSet(b, v, depth)
		}
		if v.Type().Key().Kind() != reflect.String {
			return valueErrorf("cannot encode a %s: a dictionary's keys are strings", v.Type())
		}
		m := make(map[string]any, v.Len())
		for it := v.MapRange(); it.Next(); {
			m[it.Key().String()] = it.Value().Interface()
		}
		return encodeDictionary(b, m, depth)
	case reflect.Struct:
		return valueErrorf("cannot encode the struct %s: make it a map[string]any", v.Type())
	default:
		return valueErrorf("cannot encode a value of type %s", v.Type())
	}
}

// encodeMapSet writes the keys of a map as a set, sorted by their texts so that the same map is always written the same way.
func encodeMapSet(b *strings.Builder, v reflect.Value, depth int) error {
	items := make([]string, 0, v.Len())
	for it := v.MapRange(); it.Next(); {
		var item strings.Builder
		if err := encodeAt(&item, it.Key().Interface(), depth+1); err != nil {
			return atSet(err)
		}
		items = append(items, item.String())
	}
	slices.Sort(items)
	b.WriteString(`{"set":[`)
	b.WriteString(strings.Join(items, ","))
	b.WriteString(`]}`)
	return nil
}

func encodeUnsigned(b *strings.Builder, u uint64) error {
	if u > math.MaxInt64 {
		return valueErrorf("integer %d is outside the signed 64-bit range", u)
	}
	b.WriteString(strconv.FormatUint(u, 10))
	return nil
}

// writeReal writes the tagged text of a real the way Go's encoding/json writes a float64, which is what the wire format specifies, plus the names for NaN and the infinities.
func writeReal(b *strings.Builder, f float64) {
	var text string
	switch {
	case math.IsNaN(f):
		text = "NaN"
	case math.IsInf(f, 1):
		text = "+Inf"
	case math.IsInf(f, -1):
		text = "-Inf"
	default:
		// strconv gives "-0" for negative zero already.
		abs := math.Abs(f)
		format := byte('f')
		if abs != 0 && (abs < 1e-6 || abs >= 1e21) {
			format = 'e'
		}
		buf := strconv.AppendFloat(nil, f, format, -1, 64)
		if format == 'e' {
			// Clean up e-09 to e-9, as encoding/json does.
			if n := len(buf); n >= 4 && buf[n-4] == 'e' && buf[n-3] == '-' && buf[n-2] == '0' {
				buf[n-2] = buf[n-1]
				buf = buf[:n-1]
			}
		}
		text = string(buf)
	}
	b.WriteString(`{"real":"`)
	b.WriteString(text)
	b.WriteString(`"}`)
}

// writeDate writes RFC 3339 in UTC with only the fractional digits needed. The wire format covers years 0000 to 9999.
var rfc3339 = regexp.MustCompile(`^(\d{4})-(\d\d)-(\d\d)[Tt](\d\d):(\d\d):(\d\d)(?:\.(\d{1,9}))?(?:[Zz]|([+-])(\d\d):(\d\d))$`)

// normalDate is a date as the library writes it: in UTC, with a Z, and without zeros at the end of the fraction (spec/foundation/wire.md, "Values"). Text that isn't a date comes back as it is.
func normalDate(text string) string {
	m := rfc3339.FindStringSubmatch(text)
	if m == nil {
		return text
	}
	var n [11]int
	for _, i := range []int{1, 2, 3, 4, 5, 6, 9, 10} {
		n[i], _ = strconv.Atoi(m[i])
	}
	if n[2] < 1 || n[2] > 12 || n[3] < 1 || n[3] > 31 || n[4] > 23 || n[5] > 59 || n[6] > 60 {
		return text
	}
	offset := n[9]*3600 + n[10]*60
	if m[8] == "-" {
		offset = -offset
	}
	t := time.Date(n[1], time.Month(n[2]), n[3], n[4], n[5], n[6]-offset, 0, time.UTC)
	if t.Year() < 0 || t.Year() > 9999 {
		return text
	}
	out := t.Format("2006-01-02T15:04:05")
	if fraction := strings.TrimRight(m[7], "0"); fraction != "" {
		out += "." + fraction
	}
	return out + "Z"
}

// A date with its tag in the text of a value. A dictionary that has only the key "date" looks like one, after its own tag.
var taggedDate = regexp.MustCompile(`("dictionary":)?\{"date":"([^"\\]*)"\}`)

// withNormalDates is the text of a value with each date in the library's form.
func withNormalDates(text []byte) []byte {
	return taggedDate.ReplaceAllFunc(text, func(found []byte) []byte {
		m := taggedDate.FindSubmatch(found)
		if m[1] != nil {
			return found
		}
		return []byte(`{"date":"` + normalDate(string(m[2])) + `"}`)
	})
}

func writeDate(b *strings.Builder, t time.Time) error {
	t = t.UTC()
	if y := t.Year(); y < 0 || y > 9999 {
		return valueErrorf("date year %d is outside 0000-9999", y)
	}
	b.WriteString(`{"date":"`)
	b.WriteString(t.Format("2006-01-02T15:04:05.999999999Z"))
	b.WriteString(`"}`)
	return nil
}

// writeString writes s as the core writes a string, which only escapes what JSON must. encoding/json also escapes U+2028 and U+2029, and a view's text is compared as it is.
func writeString(b *strings.Builder, s string) error {
	if !utf8.ValidString(s) {
		return valueErrorf("string is not valid UTF-8")
	}
	b.WriteByte('"')
	done := 0
	for i := range len(s) {
		c := s[i]
		if c >= 0x20 && c != '"' && c != '\\' {
			continue
		}
		b.WriteString(s[done:i])
		done = i + 1
		switch c {
		case '"', '\\':
			b.Write([]byte{'\\', c})
		case '\b':
			b.WriteString(`\b`)
		case '\t':
			b.WriteString(`\t`)
		case '\n':
			b.WriteString(`\n`)
		case '\f':
			b.WriteString(`\f`)
		case '\r':
			b.WriteString(`\r`)
		default:
			const digits = "0123456789abcdef"
			b.WriteString(`\u00`)
			b.Write([]byte{digits[c>>4], digits[c&15]})
		}
	}
	b.WriteString(s[done:])
	b.WriteByte('"')
	return nil
}

func encodeArguments(b *strings.Builder, args []any) error {
	b.WriteByte('[')
	for i, a := range args {
		if i > 0 {
			b.WriteByte(',')
		}
		if k, ok := a.(KeyPath); ok {
			b.WriteString(`{"keypath":`)
			if err := writeString(b, string(k)); err != nil {
				return within("arguments"+atIndex(i), err)
			}
		} else {
			b.WriteString(`{"value":`)
			if err := encode(b, a); err != nil {
				return within("arguments"+atIndex(i), err)
			}
		}
		b.WriteByte('}')
	}
	b.WriteByte(']')
	return nil
}

// decodeArguments reads the arguments of a canonical format, which are as encodeArguments writes them.
func decodeArguments(data []byte) ([]any, error) {
	v, err := decodeJSON(data)
	if err != nil {
		return nil, err
	}
	list, ok := v.([]any)
	if !ok {
		return nil, fmt.Errorf("the arguments are %s", data)
	}
	args := make([]any, len(list))
	for i, item := range list {
		kind, content, err := tagged(item)
		if err != nil {
			return nil, err
		}
		switch text, isText := content.(string); {
		case kind == "keypath" && isText:
			args[i] = KeyPath(text)
		case kind == "value":
			if args[i], err = decodeValue(content); err != nil {
				return nil, err
			}
		default:
			return nil, fmt.Errorf("an argument is a %q", kind)
		}
	}
	return args, nil
}

// tagged takes an object with one key apart.
func tagged(v any) (string, any, error) {
	if m, ok := v.(map[string]any); ok && len(m) == 1 {
		for tag, content := range m {
			return tag, content, nil
		}
	}
	return "", nil, fmt.Errorf("%v is not an object with one key", v)
}

// decodeValue is the Go value of what encode writes: nil, bool, string, int64, float64, time.Time, []byte, []any, NSSet or map[string]any.
func decodeValue(v any) (any, error) {
	switch x := v.(type) {
	case nil, bool, string:
		return x, nil
	case json.Number:
		return strconv.ParseInt(string(x), 10, 64)
	case []any:
		for i := range x {
			var err error
			if x[i], err = decodeValue(x[i]); err != nil {
				return nil, err
			}
		}
		return x, nil
	}
	tag, content, err := tagged(v)
	if err != nil {
		return nil, err
	}
	if m, ok := content.(map[string]any); ok && tag == "dictionary" {
		for k := range m {
			if m[k], err = decodeValue(m[k]); err != nil {
				return nil, err
			}
		}
		return m, nil
	}
	if items, ok := content.([]any); ok && tag == "set" {
		for i := range items {
			if items[i], err = decodeValue(items[i]); err != nil {
				return nil, err
			}
		}
		return NSSet(items), nil
	}
	text, ok := content.(string)
	switch {
	case ok && tag == "real":
		return strconv.ParseFloat(text, 64)
	case ok && tag == "date":
		t, err := time.Parse(time.RFC3339Nano, normalDate(text))
		if err != nil {
			return nil, &Error{Code: CodeRequestInvalid, Message: "a date can't be read, as the years of one are 0000 to 9999: " + cut(text), Phase: "request"}
		}
		return t, nil
	case ok && tag == "data":
		return base64.StdEncoding.DecodeString(text)
	}
	return nil, fmt.Errorf("%q is not a kind of value", tag)
}
