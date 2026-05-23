import type { Config } from 'tailwindcss';
import defaultTheme from 'tailwindcss/defaultTheme';

const config: Config = {
  darkMode: 'class',
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      fontFamily: {
        sans: ['Inter', ...defaultTheme.fontFamily.sans],
        display: ['"Inter Tight"', 'Inter', ...defaultTheme.fontFamily.sans],
        mono: ['"JetBrains Mono"', ...defaultTheme.fontFamily.mono],
      },
      fontSize: {
        // Tighter, finance-style sizes
        '2xs': ['0.6875rem', { lineHeight: '1rem' }],
      },
      letterSpacing: {
        tightest: '-0.04em',
      },
      colors: {
        // Neutral palette is via Tailwind's `neutral-*`. We only declare
        // single-token semantic aliases for hot indicators.
        success: {
          DEFAULT: '#22c55e', // emerald/green-500
          fg: '#16a34a',
        },
        danger: {
          DEFAULT: '#ef4444', // red-500
          fg: '#dc2626',
        },
      },
      boxShadow: {
        'subtle': '0 1px 0 0 rgba(0,0,0,0.04)',
        'subtle-dark': '0 1px 0 0 rgba(255,255,255,0.04)',
      },
      transitionTimingFunction: {
        'out-quart': 'cubic-bezier(0.25, 1, 0.5, 1)',
      },
      keyframes: {
        'fade-in': {
          from: { opacity: '0' },
          to: { opacity: '1' },
        },
        'pulse-dot': {
          '0%, 100%': { opacity: '1' },
          '50%': { opacity: '0.5' },
        },
        'toast-in': {
          from: { transform: 'translateY(8px)', opacity: '0' },
          to: { transform: 'translateY(0)', opacity: '1' },
        },
      },
      animation: {
        'fade-in': 'fade-in 150ms ease-out',
        'pulse-dot': 'pulse-dot 2s ease-in-out infinite',
        'toast-in': 'toast-in 150ms cubic-bezier(0.25, 1, 0.5, 1)',
      },
    },
  },
  plugins: [],
};

export default config;
