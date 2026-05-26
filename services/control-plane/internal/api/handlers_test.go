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
