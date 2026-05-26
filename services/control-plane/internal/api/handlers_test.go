package api

import "testing"

func TestDecimalGreaterThanZero(t *testing.T) {
	cases := []struct {
		name  string
		value string
		want  bool
	}{
		{name: "integer", value: "1", want: true},
		{name: "decimal", value: "0.0001", want: true},
		{name: "zero", value: "0", want: false},
		{name: "negative", value: "-1", want: false},
		{name: "blank", value: "", want: false},
		{name: "nonnumeric", value: "NaN", want: false},
		{name: "infinite", value: "+Inf", want: false},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := decimalGreaterThanZero(tc.value); got != tc.want {
				t.Fatalf("decimalGreaterThanZero(%q) = %v, want %v", tc.value, got, tc.want)
			}
		})
	}
}

func TestSupportedSymbolNormalization(t *testing.T) {
	cases := []struct {
		name  string
		value string
		want  bool
	}{
		{name: "exact default", value: "BTC-USD", want: true},
		{name: "case and spaces", value: " btc-usd ", want: true},
		{name: "unsupported eth", value: "ETH-USD", want: false},
		{name: "blank", value: "", want: false},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := isSupportedSymbol(tc.value); got != tc.want {
				t.Fatalf("isSupportedSymbol(%q) = %v, want %v", tc.value, got, tc.want)
			}
		})
	}
}

func TestValidClientOrderID(t *testing.T) {
	cases := []struct {
		name  string
		value string
		want  bool
	}{
		{name: "one char", value: "x", want: true},
		{name: "thirty two chars", value: "12345678901234567890123456789012", want: true},
		{name: "trims spaces", value: " abc ", want: true},
		{name: "blank", value: "   ", want: false},
		{name: "too long", value: "123456789012345678901234567890123", want: false},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := validClientOrderID(tc.value); got != tc.want {
				t.Fatalf("validClientOrderID(%q) = %v, want %v", tc.value, got, tc.want)
			}
		})
	}
}
