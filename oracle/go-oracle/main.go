// Reference-engine oracle for Go's regexp package (RE2 syntax).
//
// stdin:  {"reqs": [{"p": "<pattern>", "flags": "ims", "strs": ["..."]}]}
// stdout: per request null (rejected) or an array of 1/0 per string: does the
// pattern match the WHOLE string. With "spans": true, per string null or
// [start,end] (in runes) of the leftmost match, leftmost-longest when "longest".
// Not part of the product.
package main

import (
	"encoding/json"
	"fmt"
	"io"
	"os"
	"regexp"
	"unicode/utf8"
)

type req struct {
	P     string   `json:"p"`
	Flags string   `json:"flags"`
	Strs  []string `json:"strs"`
	Charset bool `json:"charset"`
	Spans   bool `json:"spans"`
	Longest bool `json:"longest"`
}

func main() {
	data, _ := io.ReadAll(os.Stdin)
	var in struct {
		Reqs []req `json:"reqs"`
	}
	if err := json.Unmarshal(data, &in); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
	out := make([]interface{}, 0, len(in.Reqs))
	for _, r := range in.Reqs {
		prefix := ""
		for _, f := range r.Flags {
			if f == 'i' || f == 'm' || f == 's' || f == 'U' {
				prefix += string(f)
			}
		}
		if prefix != "" {
			prefix = "(?" + prefix + ")"
		}
		src := prefix + r.P
		if len(r.Strs) > 0 || r.Charset {
			src = prefix + `\A(?:` + r.P + `)\z`
		}
		if r.Spans {
			src = prefix + r.P
		}
		re, err := regexp.Compile(src)
		if err != nil {
			out = append(out, nil)
			continue
		}
		if r.Spans {
			if r.Longest {
				re.Longest()
			}
			sp := make([]interface{}, len(r.Strs))
			for i, s := range r.Strs {
				loc := re.FindStringIndex(s)
				if loc != nil {
					sp[i] = [2]int{utf8.RuneCountInString(s[:loc[0]]), utf8.RuneCountInString(s[:loc[1]])}
				}
			}
			out = append(out, sp)
			continue
		}
		if r.Charset {
			rs := [][2]int{}
			for c := 0; c <= 0x10FFFF; c++ {
				if c >= 0xD800 && c < 0xE000 {
					continue
				}
				if re.MatchString(string(rune(c))) {
					if n := len(rs); n > 0 && rs[n-1][1]+1 == c {
						rs[n-1][1] = c
					} else {
						rs = append(rs, [2]int{c, c})
					}
				}
			}
			out = append(out, rs)
			continue
		}
		bits := make([]int, len(r.Strs))
		for i, s := range r.Strs {
			if re.MatchString(s) {
				bits[i] = 1
			}
		}
		out = append(out, bits)
	}
	b, _ := json.Marshal(out)
	fmt.Println(string(b))
}
