import { describe, it, expect, vi } from 'vitest';
import { useState } from 'react';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

vi.mock('next/navigation', () => ({ usePathname: () => '/' }));
vi.mock('@/components/NetworkSwitcher', () => ({ NetworkSwitcher: () => null }));
vi.mock('@/components/WalletButton', () => ({ WalletButton: () => null }));

import MobileDrawer from '@/components/MobileDrawer';

function Harness() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Open menu</button>
      <MobileDrawer isOpen={open} onClose={() => setOpen(false)} navLinks={[{ name: 'Events', href: '/events' }]} />
    </>
  );
}

describe('MobileDrawer accessibility (#1786)', () => {
  it('is not tabbable when closed', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    expect(screen.queryByRole('link', { name: 'Events' })).not.toBeInTheDocument();
    await user.tab();
    await user.tab();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('takes focus, closes on Escape and returns focus', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'Open menu' });
    await user.click(opener);
    expect(screen.getByRole('dialog')).toContainElement(document.activeElement as HTMLElement);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });
});
