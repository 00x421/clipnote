import { useCallback, useRef } from 'react';
import type { AppAction } from '../store/AppContext';
import * as api from './useApi';

interface UseAppActionsParams {
  dispatch: React.Dispatch<AppAction>;
}

export function useAppActions({ dispatch }: UseAppActionsParams) {
  const settingsTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSettingsRef = useRef<Record<string, string>>({});

  const handleUpdateSetting = useCallback((key: string, value: string) => {
    dispatch({ type: 'SET_SETTING', payload: { key, value } });
    pendingSettingsRef.current[key] = value;
    if (settingsTimerRef.current) clearTimeout(settingsTimerRef.current);
    settingsTimerRef.current = setTimeout(() => {
      const pending = { ...pendingSettingsRef.current };
      pendingSettingsRef.current = {};
      Object.entries(pending).forEach(([k, v]) => api.setSetting(k, v).catch(e => console.error(`Failed to persist setting ${k}:`, e)));
    }, 200);
  }, [dispatch]);

  return { handleUpdateSetting };
}
