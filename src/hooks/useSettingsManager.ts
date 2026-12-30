// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useCallback, useRef } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import * as api from './useApi';
import type { Settings } from '../types';
import type { AppAction } from '../store/AppContext';

interface UseSettingsManagerParams {
  settings: Settings;
  dispatch: React.Dispatch<AppAction>;
}

export function useSettingsManager({ settings, dispatch }: UseSettingsManagerParams) {
  const [bgImageUrl, setBgImageUrl] = useState('');
  const pendingRef = useRef<Map<string, string>>(new Map());
  const timerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    if (!settings.background_image) {
      setBgImageUrl('');
      return;
    }
    api.getBackgroundImagePath().then(path => {
      setBgImageUrl(path ? convertFileSrc(path) : '');
    }).catch(e => { console.warn('background image:', e); setBgImageUrl(''); });
  }, [settings.background_image]);

  const updateSetting = useCallback((key: string, value: string) => {
    dispatch({ type: 'SET_SETTING', payload: { key, value } });
    pendingRef.current.set(key, value);
    if (timerRef.current !== undefined) clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      const batch = new Map(pendingRef.current);
      pendingRef.current.clear();
      for (const [k, v] of batch) {
        api.setSetting(k, v).catch(() => {
          api.getSettings().then(s => dispatch({ type: 'SET_SETTINGS', payload: s }));
        });
      }
    }, 200);
  }, [dispatch]);

  useEffect(() => {
    return () => {
      if (timerRef.current !== undefined) clearTimeout(timerRef.current);
    };
  }, []);

  return { bgImageUrl, updateSetting };
}
