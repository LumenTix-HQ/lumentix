import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';

const analyze = vi.fn();
vi.mock('@/lib/scheduling', () => ({
  schedulingService: { analyzeOptimalTiming: (...a: unknown[]) => analyze(...a) },
  detect_schedule_conflict: vi.fn(),
  suggest_alternative_slots: vi.fn(),
  resolve_conflict: vi.fn(),
}));

import SchedulingPage from '@/app/scheduling/page';

function fillAndAnalyze() {
  render(<SchedulingPage />);
  fireEvent.change(screen.getAllByRole('combobox')[0], { target: { value: 'conference' } });
  fireEvent.change(screen.getByPlaceholderText('Event location'), { target: { value: 'Lagos' } });
  fireEvent.click(screen.getByRole('button', { name: /analyze optimal timing/i }));
}

describe('scheduling page (#1785)', () => {
  it('shows the analysis returned by the API', async () => {
    analyze.mockResolvedValue({
      recommendedStartDate: '2027-03-01T18:00:00Z',
      recommendedEndDate: '2027-03-01T20:00:00Z',
      confidence: 0.5,
      factors: { seasonalScore: 0, competitionScore: 0, demographicScore: 0, historicalPerformance: 0 },
      reasoning: ['From the API'],
    });
    fillAndAnalyze();
    expect(await screen.findByText('From the API')).toBeInTheDocument();
    expect(analyze).toHaveBeenCalledWith({ category: 'conference', location: 'Lagos', duration: 2 });
  });

  it('shows the error from the API', async () => {
    analyze.mockRejectedValue(new Error('Forbidden'));
    fillAndAnalyze();
    expect(await screen.findByRole('alert')).toHaveTextContent('Forbidden');
  });
});
