package identity

import (
	"context"
	"crypto/rand"
	"encoding/base64"
	"regexp"
	"strings"
	"testing"
	"time"

	"golang.org/x/crypto/argon2"
	"golang.org/x/crypto/bcrypt"
)

var contractForm = regexp.MustCompile(`^\$argon2id\$v=19\$m=47104,t=1,p=1\$[A-Za-z0-9+/]{22}\$[A-Za-z0-9+/]{43}$`)

func TestAPasswordIsKeptAsTheContractsPHCString(t *testing.T) {
	hasher := NewHasher()
	first, err := hasher.Make(context.Background(), "fake test password")
	if err != nil {
		t.Fatal(err)
	}
	second, _ := hasher.Make(context.Background(), "fake test password")

	if !contractForm.MatchString(first) || len(first) != 97 {
		t.Fatalf("not the contract's form: %s", first)
	}
	if first == second {
		t.Fatal("two hashes of one password share a salt")
	}
}

func TestEveryByteOfAPasswordCounts(t *testing.T) {
	hasher := NewHasher()
	long := strings.Repeat("x", 72)
	stored, _ := hasher.Make(context.Background(), long+"A")

	for password, want := range map[string]bool{long + "A": true, long + "B": false, long: false, long + "A ": false, " " + long + "A": false} {
		matches, current, err := hasher.Check(context.Background(), password, stored)
		if err != nil || matches != want || !current {
			t.Errorf("%q: matches %v, current %v, err %v; want matches %v", password[len(password)-3:], matches, current, err, want)
		}
	}
}

func TestAHashIsCheckedByTheParametersItNames(t *testing.T) {
	salt := make([]byte, 16)
	_, _ = rand.Read(salt)
	stored := encode(parameters{memoryKiB: 8192, passes: 2, lanes: 2}, salt, argon2.IDKey([]byte("older"), salt, 2, 8192, 2, 32))

	matches, current, err := NewHasher().Check(context.Background(), "older", stored)
	if err != nil || !matches || current {
		t.Fatalf("matches %v, current %v, err %v: it signs in once, and is to be made again", matches, current, err)
	}
}

func TestNothingButArgon2idOfVersion19IsAPassword(t *testing.T) {
	good, _ := NewHasher().Make(context.Background(), "fake test password")
	bcrypted, _ := bcrypt.GenerateFromPassword([]byte("fake test password"), bcrypt.MinCost)
	salt := base64.RawStdEncoding.EncodeToString(make([]byte, 16))
	tag := base64.RawStdEncoding.EncodeToString(make([]byte, 32))
	parts := strings.Split(good, "$")

	for name, stored := range map[string]string{
		"bcrypt":          string(bcrypted),
		"bcrypt as 2y":    "$2y$" + strings.TrimPrefix(string(bcrypted), "$2a$"),
		"argon2i":         strings.Replace(good, "argon2id", "argon2i", 1),
		"version 16":      strings.Replace(good, "v=19", "v=16", 1),
		"empty":           "",
		"plain":           "fake test password",
		"padded":          good + "=",
		"cut":             good[:len(good)-1],
		"extra field":     good + "$x",
		"memory too big":  "$argon2id$v=19$m=4294967295,t=1,p=1$" + salt + "$" + tag,
		"passes too many": "$argon2id$v=19$m=47104,t=999999,p=1$" + salt + "$" + tag,
		"lanes too many":  "$argon2id$v=19$m=47104,t=1,p=255$" + salt + "$" + tag,
		"zero passes":     "$argon2id$v=19$m=47104,t=0,p=1$" + salt + "$" + tag,
		"signed memory":   "$argon2id$v=19$m=+47104,t=1,p=1$" + salt + "$" + tag,
		"leading zero":    "$argon2id$v=19$m=047104,t=1,p=1$" + salt + "$" + tag,
		"short salt":      "$argon2id$v=19$m=47104,t=1,p=1$" + parts[4][:4] + "$" + tag,
		"no tag":          "$argon2id$v=19$m=47104,t=1,p=1$" + salt + "$",
	} {
		started := time.Now()
		matches, _, err := NewHasher().Check(context.Background(), "fake test password", stored)
		if err != nil || matches {
			t.Errorf("%s: matches %v, err %v", name, matches, err)
		}
		if time.Since(started) > 5*time.Second {
			t.Errorf("%s: took %s, so a stored string can make a check cost more than it should", name, time.Since(started))
		}
	}
}

func TestHashingIsBoundedAndGivesUpWithItsRequest(t *testing.T) {
	hasher := NewHasher()
	for range MaxConcurrentHashes {
		hasher.slots <- struct{}{}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Millisecond)
	defer cancel()

	if _, err := hasher.Make(ctx, "waiting"); err == nil {
		t.Fatal("a fifth hash ran while four held every slot")
	}
	if _, _, err := hasher.Check(ctx, "waiting", "not a hash"); err == nil {
		t.Fatal("a check of nothing ran while four held every slot")
	}
}
