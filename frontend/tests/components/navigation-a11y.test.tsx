import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import MobileDrawer from '@/components/MobileDrawer';
import { WalletButton } from '@/components/WalletButton';
vi.mock('next/navigation', () => ({ usePathname: () => '/events' }));
vi.mock('next/link', () => ({ default: ({ children, href, ...p }: any) => <a href={href} {...p}>{children}</a> }));
vi.mock('@/hooks/useWalletConnection', () => ({ useWalletConnection: () => ({ publicKey: null, isConnected: false, isConnecting: false, connectionError: null, connectWallet: vi.fn(), disconnectWallet: vi.fn(), clearError: vi.fn() }) }));
vi.mock('@/components/NetworkSwitcher', () => ({ NetworkSwitcher: () => <div /> }));
describe('Navigation a11y', () => {
  it('marks closed drawer inert and closes on Escape', () => {
    const onClose = vi.fn();
    const { rerender } = render(<MobileDrawer isOpen={false} onClose={onClose} navLinks={[{ name: 'Events', href: '/events' }]} isAuthenticated={false} user={null} />);
    expect(document.getElementById('mobile-drawer')).toHaveAttribute('inert');
    rerender(<MobileDrawer isOpen={true} onClose={onClose} navLinks={[{ name: 'Events', href: '/events' }]} isAuthenticated={false} user={null} />);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
  it('toggles WalletButton aria-expanded and closes on Escape', () => {
    render(<WalletButton />);
    const btn = screen.getByRole('button', { name: /connect wallet/i });
    fireEvent.click(btn);
    expect(btn).toHaveAttribute('aria-expanded', 'true');
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(btn).toHaveAttribute('aria-expanded', 'false');
  });
});
