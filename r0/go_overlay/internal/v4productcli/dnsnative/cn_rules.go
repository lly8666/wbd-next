package dnsnative

// CN rules are DNS-QNAME classification only. They never alter the real A
// address, do not implement FakeIP or match per-IP data-plane packets.
// Build provenance: v2fly/domain-list-community geolocation-cn, pinned by
// the legacy deterministic importer and the exact output SHA below.
import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"regexp"
	"regexp/syntax"
	"sort"
	"strings"
)

const (
	PinnedCNSourceCommit = "41504eae2a11f305fe88cfc605cf6c105a80bf5a"
	PinnedCNSHA256       = "45496d28e7a90472274fdf6c23afd43a0e478f9127dea241b628ca730863b1d6"
	PinnedCNRuleCount    = 8503
	MaxCNSnapshotBytes   = 6000000
	maxCNRules           = 150000
	maxKeywords          = 512
	maxRegexRules        = 64
	maxRegexRuleCost     = 1024
	maxRegexTotalCost    = 8192
)

type CNRules struct {
	suffix   map[string]struct{}
	exact    map[string]struct{}
	keywords []string
	regex    []*regexp.Regexp
	total    int
	digest   string
}
type CNStats struct {
	Total   int
	Domain  int
	Full    int
	Keyword int
	Regex   int
	SHA256  string
}

func validDNSName(s string) bool {
	if s == "" || len(s) > 253 || strings.HasSuffix(s, ".") {
		return false
	}
	for _, label := range strings.Split(s, ".") {
		if label == "" || len(label) > 63 || label[0] == '-' || label[len(label)-1] == '-' {
			return false
		}
		for _, b := range []byte(label) {
			if !((b >= 'a' && b <= 'z') || (b >= '0' && b <= '9') || b == '-') {
				return false
			}
		}
	}
	return true
}
func validKeyword(s string) bool {
	if s == "" || len(s) > 512 {
		return false
	}
	for _, b := range []byte(s) {
		if b < 33 || b > 126 || b == '@' || b == '&' {
			return false
		}
	}
	return true
}

// LoadPinnedCN explicitly requires the authentic importer-produced bytes.
// Every include/@attribute/affiliation has already been resolved by the
// source-pinned Python importer. Regex rules are compiled, not downgraded
// into suffixes or silently ignored. This function never downloads data.
func LoadPinnedCN(raw []byte) (*CNRules, error) {
	if len(raw) <= 10000 || len(raw) >= MaxCNSnapshotBytes {
		return nil, fmt.Errorf("CN rules size invalid")
	}
	expected, _ := hex.DecodeString(PinnedCNSHA256)
	sum := sha256.Sum256(raw)
	if !bytes.Equal(sum[:], expected) {
		return nil, fmt.Errorf("CN geosite SHA256 mismatch: fail closed")
	}
	return loadTypedCN(raw, true)
}

// LoadCN accepts main's canonical text (suffix, =exact, keyword:, regexp:)
// and legacy Android typed text. Normalize once before the Rust M4 handoff.
func LoadCN(raw []byte) (*CNRules, error) {
	if len(raw) == 0 || len(raw) >= MaxCNSnapshotBytes {
		return nil, fmt.Errorf("CN rules size invalid")
	}
	seen := make(map[string]struct{})
	for rest := string(raw); rest != ""; {
		var line string
		line, rest, _ = strings.Cut(rest, "\n")
		s := strings.TrimSpace(line)
		if s == "" {
			continue
		}
		if len(s) > 530 {
			return nil, fmt.Errorf("CN rule too long")
		}
		kind, value := "domain", s
		if strings.HasPrefix(s, "=") {
			kind, value = "full", s[1:]
		} else if i := strings.IndexByte(s, ':'); i >= 0 {
			kind, value = s[:i], s[i+1:]
		}
		if kind != "regexp" {
			value = strings.ToLower(value)
			if kind == "domain" || kind == "full" {
				value = strings.TrimSuffix(value, ".")
			}
		}
		seen[kind+":"+value] = struct{}{}
		if len(seen) > maxCNRules {
			return nil, fmt.Errorf("CN rule count exceeds cap")
		}
	}
	if len(seen) == 0 {
		return nil, fmt.Errorf("CN rule count invalid")
	}
	lines := make([]string, 0, len(seen))
	for line := range seen {
		lines = append(lines, line)
	}
	sort.Strings(lines)
	return loadTypedCN([]byte(strings.Join(lines, "\n")+"\n"), false)
}
func loadTypedCN(raw []byte, pinned bool) (*CNRules, error) {
	if len(raw) == 0 || len(raw) >= MaxCNSnapshotBytes || raw[len(raw)-1] != '\n' {
		return nil, fmt.Errorf("CN rules size or format invalid")
	}
	sum := sha256.Sum256(raw)
	r := &CNRules{suffix: make(map[string]struct{}), exact: make(map[string]struct{}), digest: hex.EncodeToString(sum[:])}
	var previous string
	regexBudget := maxRegexTotalCost
	for rest := string(raw); rest != ""; {
		var line string
		line, rest, _ = strings.Cut(rest, "\n")
		if line == "" || len(line) > 530 || line <= previous {
			return nil, fmt.Errorf("CN rules empty, unordered or duplicated")
		}
		previous = line
		colon := strings.IndexByte(line, ':')
		if colon < 1 || colon >= len(line)-1 {
			return nil, fmt.Errorf("CN rule missing type/value")
		}
		kind, value := line[:colon], line[colon+1:]
		if len(value) > 512 {
			return nil, fmt.Errorf("CN rule too long")
		}
		r.total++
		if r.total > maxCNRules {
			return nil, fmt.Errorf("CN rule count exceeds cap")
		}
		switch kind {
		case "domain", "full":
			if !validDNSName(value) {
				return nil, fmt.Errorf("invalid CN domain rule")
			}
			if kind == "domain" {
				r.suffix[value] = struct{}{}
			} else {
				r.exact[value] = struct{}{}
			}
		case "keyword":
			if !validKeyword(value) || len(r.keywords) >= maxKeywords {
				return nil, fmt.Errorf("invalid or excessive CN keywords")
			}
			r.keywords = append(r.keywords, value)
		case "regexp":
			if len(r.regex) >= maxRegexRules {
				return nil, fmt.Errorf("too many CN regex rules")
			}
			expr := "(?i)" + value
			parsed, err := syntax.Parse(expr, syntax.Perl)
			if err != nil {
				return nil, fmt.Errorf("unsupported CN regexp")
			}
			cost := regexCost(parsed)
			if cost > maxRegexRuleCost || cost > regexBudget {
				return nil, fmt.Errorf("CN regex program budget exceeded")
			}
			regexBudget -= cost
			re, err := regexp.Compile(expr) // same Go RE2 syntax, no backtracking engine
			if err != nil {
				return nil, fmt.Errorf("unsupported CN regexp")
			}
			r.regex = append(r.regex, re)
		default:
			return nil, fmt.Errorf("unknown CN rule type %q", kind)
		}
	}
	if pinned && (r.total != PinnedCNRuleCount || len(r.suffix) != 8431 ||
		len(r.exact) != 69 || len(r.regex) != 3 || len(r.keywords) != 0) {
		return nil, fmt.Errorf("CN geosite type/count differs from pinned source")
	}
	return r, nil
}

// Check expanded expression size *before* regexp.Compile/syntax.Simplify.
// A short imported expression can otherwise multiply nodes via repetitions.
func regexCost(r *syntax.Regexp) int {
	cost := 1 + len(r.Rune)
	for _, c := range r.Sub {
		cost += regexCost(c)
		if cost > maxRegexRuleCost {
			return maxRegexRuleCost + 1
		}
	}
	if r.Op == syntax.OpRepeat {
		repeat := r.Max
		if repeat < 0 {
			repeat = r.Min + 1
		}
		cost += repeat * (cost + 2)
	}
	if cost > maxRegexRuleCost {
		return maxRegexRuleCost + 1
	}
	return cost
}
func (r *CNRules) Stats() CNStats {
	if r == nil {
		return CNStats{}
	}
	return CNStats{Total: r.total, Domain: len(r.suffix), Full: len(r.exact),
		Keyword: len(r.keywords), Regex: len(r.regex), SHA256: r.digest}
}

// Match accepts normalized ASCII DNS names only. Labels are exact for
// 'domain' suffixes: mynotbaidu.com cannot match baidu.com. CNAME targets
// never retroactively change the original query's path.
func (r *CNRules) Match(name string) bool {
	if r == nil {
		return false
	}
	name = strings.ToLower(strings.TrimSuffix(name, "."))
	if !validDNSName(name) {
		return false
	}
	if _, yes := r.exact[name]; yes {
		return true
	}
	for suffix := name; suffix != ""; {
		if _, yes := r.suffix[suffix]; yes {
			return true
		}
		dot := strings.IndexByte(suffix, '.')
		if dot < 0 {
			break
		}
		suffix = suffix[dot+1:]
	}
	for _, word := range r.keywords {
		if strings.Contains(name, word) {
			return true
		}
	}
	for _, re := range r.regex {
		if re.MatchString(name) {
			return true
		}
	}
	return false
}

// ReadPinnedCN is bounded even when the caller supplies a pipe or procfs
// pseudo-file with unknown length; the caller controls the exact path.
func ReadPinnedCN(reader io.Reader) (*CNRules, error) {
	if reader == nil {
		return nil, errors.New("missing CN geosite source")
	}
	raw, err := io.ReadAll(io.LimitReader(reader, MaxCNSnapshotBytes+1))
	if err != nil {
		return nil, err
	}
	return LoadPinnedCN(raw)
}
