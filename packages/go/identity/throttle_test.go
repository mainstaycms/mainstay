package identity

import (
	"testing"
	"time"
)

func TestFiveTriesInAMinuteThatBeginsWithTheFirst(t *testing.T) {
	throttle := NewThrottle()
	start := time.Date(2026, 12, 19, 10, 0, 0, 0, time.UTC)
	key := ThrottleKey("A@Example.test", "10.0.0.1")

	for try := range MaxSignIns {
		if !throttle.Take(start.Add(time.Duration(try)*10*time.Second), key) {
			t.Fatalf("try %d was refused", try+1)
		}
	}
	if throttle.Take(start.Add(50*time.Second), key) {
		t.Fatal("a sixth try was taken")
	}
	if throttle.Take(start.Add(59*time.Second), key) {
		t.Fatal("the minute ended early")
	}
	if !throttle.Take(start.Add(time.Minute), key) {
		t.Fatal("the minute is up and the try was refused")
	}
}

func TestCaseAndSpacesOfAnEmailAreOneKey(t *testing.T) {
	if ThrottleKey("  A@Example.test\u00a0", "10.0.0.1") != ThrottleKey("a@example.test", "10.0.0.1") {
		t.Fatal("the same email typed otherwise is another key")
	}
	if ThrottleKey("a@example.test", "10.0.0.1") == ThrottleKey("a@example.test", "10.0.0.2") {
		t.Fatal("two addresses share a key")
	}
}

func TestASuccessClearsTheCountAndAnotherKeyIsApart(t *testing.T) {
	throttle := NewThrottle()
	now := time.Now()
	for range MaxSignIns {
		throttle.Take(now, "a")
	}
	if !throttle.Take(now, "b") {
		t.Fatal("another key was refused")
	}
	throttle.Clear("a")
	if !throttle.Take(now, "a") {
		t.Fatal("a cleared key was refused")
	}
}

func TestTheThrottleHoldsNoMoreThanItsBound(t *testing.T) {
	throttle := NewThrottle()
	now := time.Now()
	for i := range maxThrottleKeys {
		throttle.windows[[32]byte{byte(i), byte(i >> 8), byte(i >> 16), 1}] = window{opened: now, tries: 1}
	}
	if throttle.Take(now, "one more") {
		t.Fatal("a new key was taken beyond the bound")
	}
	if !throttle.Take(now.Add(ThrottleWindow), "one more") {
		t.Fatal("the windows that are over were not swept")
	}
}
