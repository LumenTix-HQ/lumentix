'use client';

import React, { createContext, useContext, useEffect, useState, useCallback } from 'react';
import { WalletContextType, WalletState, WalletType, NetworkType } from '@/types/wallet';
import { connectFreighter, isFreighterAvailable } from '@/lib/stellar/freighter';
import { getConnector } from '@/lib/stellar/connectors';
import { getNetwork } from '@stellar/freighter-api';
import {
  saveWalletData,
  getStoredWalletData,
  clearWalletData,
} from '@/lib/stellar/wallet-utils';

const INITIAL: WalletState = {
  isConnected: false,
  publicKey: null,
  walletType: null,
  network: NetworkType.TESTNET,
  balance: null,
  isLoading: false,
  error: null,
};

const EXPECTED: NetworkType =
  (process.env.NEXT_PUBLIC_STELLAR_NETWORK as NetworkType) ?? NetworkType.TESTNET;

const WalletContext = createContext<WalletContextType | undefined>(undefined);

async function checkNetworkMismatch(storedNetwork: NetworkType): Promise<boolean> {
  try {
    const result = await getNetwork();
    const freighterNet = typeof result === 'string' ? result : (result as { network?: string }).network ?? '';
    if (!freighterNet) return false;
    const appNet = EXPECTED === NetworkType.MAINNET ? 'PUBLIC' : 'TESTNET';
    return freighterNet.toUpperCase() !== appNet.toUpperCase();
  } catch {
    return false;
  }
}

export function WalletProvider({ children }: { children: React.ReactNode }) {
  const [state, setState] = useState<WalletState>(INITIAL);
  const [showInstallPrompt, setShowInstallPrompt] = useState(false);
  const [networkMismatch, setNetworkMismatch] = useState(false);

  useEffect(() => {
    const stored = getStoredWalletData();
    if (!stored) return;

    setState(prev => ({ ...prev, isLoading: true }));

    (async () => {
      try {
        if (stored.walletType === WalletType.FREIGHTER) {
          const available = await isFreighterAvailable();
          if (!available) {
            clearWalletData();
            setState({ ...INITIAL });
            return;
          }

          const publicKey = await connectFreighter(stored.network);

          if (publicKey === stored.publicKey) {
            setState({
              isConnected: true,
              publicKey,
              walletType: WalletType.FREIGHTER,
              network: stored.network,
              balance: null,
              isLoading: false,
              error: null,
            });

            const mismatch = await checkNetworkMismatch(stored.network);
            setNetworkMismatch(mismatch);
          } else {
            clearWalletData();
            setState({ ...INITIAL });
          }
        }
      } catch {
        clearWalletData();
        setState({ ...INITIAL });
      }
    })();
  }, []);

  const connect = useCallback(async (walletType: WalletType) => {
    setState(prev => ({ ...prev, isLoading: true, error: null }));
    setShowInstallPrompt(false);
    try {
      const connector = getConnector(walletType);
      if (!(await connector.isAvailable())) {
        setShowInstallPrompt(true);
        throw new Error('Wallet is not installed');
      }
      const publicKey = await connector.connect(state.network);

      const next: WalletState = {
        ...state, isConnected: true, publicKey, walletType, isLoading: false, error: null,
      };

      setState(next);

      saveWalletData({
        walletType,
        publicKey,
        network: state.network,
      });

      const mismatch = await checkNetworkMismatch(state.network);
      setNetworkMismatch(mismatch);
    } catch (error) {
      const errorMessage = error instanceof Error ? error.message : 'Failed to connect wallet';

      setState((prev) => ({
        ...prev,
        isLoading: false,
        error: errorMessage,
      }));

      throw error;
    }
  }, [state]);

  const disconnect = useCallback(() => {
    const activeType = state.walletType;
    if (activeType) {
      // Tear down any wallet-side session (WalletConnect); best-effort.
      getConnector(activeType).disconnect().catch(() => { /* non-fatal */ });
    }
    clearWalletData();
    setNetworkMismatch(false);
    setState({ ...INITIAL });
  }, [state.walletType]);

  const switchNetwork = useCallback(async (network: NetworkType) => {
    if (!state.isConnected || !state.walletType) {
      setState(prev => ({ ...prev, network }));
      return;
    }
    setState(prev => ({ ...prev, isLoading: true, error: null }));
    try {
      // Re-establish the connection on the requested network uniformly across
      // all wallet types via their connector.
      const publicKey = await getConnector(state.walletType).connect(network);

      const newState: WalletState = {
        ...state,
        publicKey,
        network,
        isLoading: false,
        error: null,
      };

      setState(newState);

      saveWalletData({
        walletType: state.walletType,
        publicKey,
        network,
      });

      setNetworkMismatch(false);
    } catch (error) {
      const errorMessage = error instanceof Error ? error.message : 'Failed to switch network';

      setState((prev) => ({
        ...prev,
        isLoading: false,
        error: errorMessage,
      }));

      throw error;
    }
  }, [state]);

  const getBalance = useCallback(async () => {
    if (!state.publicKey) return;
    try {
      const { Horizon } = await import('@stellar/stellar-sdk');
      const server = new Horizon.Server(
        state.network === NetworkType.MAINNET
          ? 'https://horizon.stellar.org'
          : 'https://horizon-testnet.stellar.org',
      );
      const account = await server.loadAccount(state.publicKey);
      const xlm = account.balances.find(
        (b: { asset_type: string; balance: string }) => b.asset_type === 'native',
      );
      setState(prev => ({ ...prev, balance: xlm?.balance ?? '0' }));
    } catch { /* non-fatal */ }
  }, [state.publicKey, state.network]);

  /**
   * WalletConnect protocol session methods
   */
  const initiate_wallet_connect = useCallback(async (network?: NetworkType) => {
    const connector = getConnector(WalletType.WALLET_CONNECT) as any;
    if (typeof connector.initiate_wallet_connect === 'function') {
      return connector.initiate_wallet_connect(network ?? state.network);
    }
    throw new Error('WalletConnect connector initiate_wallet_connect not supported');
  }, [state.network]);

  const approve_wallet_session = useCallback(async (proposalOrApproval?: any) => {
    setState(prev => ({ ...prev, isLoading: true, error: null }));
    try {
      const connector = getConnector(WalletType.WALLET_CONNECT) as any;
      const res = await connector.approve_wallet_session(proposalOrApproval);
      const next: WalletState = {
        ...state,
        isConnected: true,
        publicKey: res.publicKey,
        walletType: WalletType.WALLET_CONNECT,
        isLoading: false,
        error: null,
      };
      setState(next);
      saveWalletData({
        walletType: WalletType.WALLET_CONNECT,
        publicKey: res.publicKey,
        network: state.network,
      });
      return res;
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to approve wallet session';
      setState(prev => ({ ...prev, isLoading: false, error: msg }));
      throw err;
    }
  }, [state]);

  const disconnect_wallet = useCallback(async (topic?: string) => {
    const connector = getConnector(WalletType.WALLET_CONNECT) as any;
    if (typeof connector.disconnect_wallet === 'function') {
      await connector.disconnect_wallet(topic);
    }
    disconnect();
  }, [disconnect]);

  const value: WalletContextType = {
    ...state,
    connect,
    disconnect,
    switchNetwork,
    getBalance,
    connectWallet: () => connect(WalletType.FREIGHTER),
    disconnectWallet: disconnect,
    networkMismatch,
    initiate_wallet_connect,
    approve_wallet_session,
    disconnect_wallet,
    initiateWalletConnect: initiate_wallet_connect,
    approveWalletSession: approve_wallet_session,
  };

  return (
    <WalletContext.Provider value={value}>
      {showInstallPrompt && (
        <div className="fixed top-4 right-4 z-50 max-w-sm">
          <div className="bg-yellow-500/10 border border-yellow-500/20 rounded-xl p-4 shadow-xl">
            <p className="font-semibold text-yellow-400 text-sm">Freighter not found</p>
            <p className="text-yellow-300/70 text-xs mt-1">
              Install the Freighter browser extension to connect your Stellar wallet.
            </p>
            <div className="flex items-center gap-3 mt-3">
              <a
                href="https://freighter.app"
                target="_blank"
                rel="noopener noreferrer"
                className="text-xs font-semibold text-yellow-400 underline hover:text-yellow-300 transition-colors"
              >
                Install Freighter
              </a>
              <button
                onClick={() => setShowInstallPrompt(false)}
                className="text-xs text-yellow-500/60 hover:text-yellow-300 ml-auto transition-colors"
              >
                Dismiss
              </button>
            </div>
          </div>
        </div>
      )}
      {children}
    </WalletContext.Provider>
  );
}

export function useWallet(): WalletContextType {
  const ctx = useContext(WalletContext);
  if (!ctx) throw new Error('useWallet must be used within WalletProvider');
  return ctx;
}
