import * as React from 'react';
import { Suspense, lazy } from 'react';
import { BrowserRouter, Route, Routes } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { TooltipProvider } from '@/components/ui/tooltip';
import { Toaster } from '@/components/ui/toast';
import { Shell } from '@/components/layout/Shell';
import { PageSkeleton } from '@/components/domain/PageSkeleton';

const DashboardPage = lazy(() => import('@/pages/DashboardPage').then((m) => ({ default: m.DashboardPage })));
const TradingPage = lazy(() => import('@/pages/TradingPage').then((m) => ({ default: m.TradingPage })));
const RiskPage = lazy(() => import('@/pages/RiskPage').then((m) => ({ default: m.RiskPage })));
const ReplayPage = lazy(() => import('@/pages/ReplayPage').then((m) => ({ default: m.ReplayPage })));
const AmmPage = lazy(() => import('@/pages/AmmPage').then((m) => ({ default: m.AmmPage })));
const MevPage = lazy(() => import('@/pages/MevPage').then((m) => ({ default: m.MevPage })));
const GamesPage = lazy(() => import('@/pages/GamesPage').then((m) => ({ default: m.GamesPage })));
const CopilotPage = lazy(() => import('@/pages/CopilotPage').then((m) => ({ default: m.CopilotPage })));
const AboutPage = lazy(() => import('@/pages/AboutPage').then((m) => ({ default: m.AboutPage })));
const NotFoundPage = lazy(() => import('@/pages/NotFoundPage').then((m) => ({ default: m.NotFoundPage })));

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // Long staleTime for non-realtime queries; specific queries override.
      staleTime: 15_000,
      // Avoid hammering when the UI is reopened.
      refetchOnWindowFocus: false,
      retry: 1,
    },
  },
});

export function App(): React.ReactElement {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={150}>
        <Toaster>
          <BrowserRouter>
            <Routes>
              <Route element={<Shell />}>
                <Route
                  index
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <DashboardPage />
                    </Suspense>
                  }
                />
                <Route
                  path="trading"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <TradingPage />
                    </Suspense>
                  }
                />
                <Route
                  path="risk"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <RiskPage />
                    </Suspense>
                  }
                />
                <Route
                  path="replay"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <ReplayPage />
                    </Suspense>
                  }
                />
                <Route
                  path="amm"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <AmmPage />
                    </Suspense>
                  }
                />
                <Route
                  path="mev"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <MevPage />
                    </Suspense>
                  }
                />
                <Route
                  path="games"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <GamesPage />
                    </Suspense>
                  }
                />
                <Route
                  path="copilot"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <CopilotPage />
                    </Suspense>
                  }
                />
                <Route
                  path="about"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <AboutPage />
                    </Suspense>
                  }
                />
                <Route
                  path="*"
                  element={
                    <Suspense fallback={<PageSkeleton />}>
                      <NotFoundPage />
                    </Suspense>
                  }
                />
              </Route>
            </Routes>
          </BrowserRouter>
        </Toaster>
      </TooltipProvider>
    </QueryClientProvider>
  );
}
