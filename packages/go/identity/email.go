package identity

import (
	"strings"
)

// MaxEmailLength is as long as an account's email may be, in bytes.
const MaxEmailLength = 255

const (
	maxLocalPartLength = 64
	maxLabelLength     = 63
	localSymbols       = "!#$%&'*+/=?^_`{|}~-"
)

// NormalizedEmail is an email as accounts store it: trimmed of the characters
// Laravel's TrimStrings trims, and in lower case. Only ASCII letters are
// lowered, so no letter of another script becomes one an address may hold.
func NormalizedEmail(typed string) string {
	return asciiLower(TrimmedEmail(typed))
}

// TrimmedEmail is an email as it was typed, less what surrounds it.
func TrimmedEmail(typed string) string {
	return Trimmed(typed)
}

// Trimmed is any text typed, less what surrounds it, as TrimStrings leaves it.
func Trimmed(typed string) string {
	return strings.TrimFunc(typed, isTrimmed)
}

// isTrimmed is Unicode white space, the three invisible characters
// TrimStrings adds to it, and NUL, which the PHP app's input drops.
func isTrimmed(r rune) bool {
	switch r {
	case '\u200b', '\u200e', '\ufeff', 0:
		return true
	}

	return strings.TrimSpace(string(r)) == ""
}

func asciiLower(text string) string {
	return strings.Map(func(r rune) rune {
		if r >= 'A' && r <= 'Z' {
			return r + 'a' - 'A'
		}

		return r
	}, text)
}

// IsEmail says the text is a bare ASCII address, as an account has: dot-separated
// atoms before the last @, dot-separated host labels after it.
func IsEmail(email string) bool {
	at := strings.LastIndexByte(email, '@')
	if at < 0 || len(email) > MaxEmailLength {
		return false
	}

	return isLocalPart(email[:at]) && isDomain(email[at+1:])
}

func isLocalPart(local string) bool {
	if len(local) > maxLocalPartLength {
		return false
	}
	for _, atom := range strings.Split(local, ".") {
		if atom == "" || strings.IndexFunc(atom, func(r rune) bool { return !isAtomSymbol(r) }) >= 0 {
			return false
		}
	}

	return true
}

func isDomain(domain string) bool {
	for _, label := range strings.Split(domain, ".") {
		if len(label) == 0 || len(label) > maxLabelLength || label[0] == '-' || label[len(label)-1] == '-' ||
			strings.IndexFunc(label, func(r rune) bool { return !isLabelSymbol(r) }) >= 0 {
			return false
		}
	}

	return true
}

func isAtomSymbol(r rune) bool {
	return isASCIIAlphanumeric(r) || strings.ContainsRune(localSymbols, r)
}

func isLabelSymbol(r rune) bool {
	return isASCIIAlphanumeric(r) || r == '-'
}

func isASCIIAlphanumeric(r rune) bool {
	return r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || r >= '0' && r <= '9'
}
