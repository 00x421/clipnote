import { convertFileSrc } from '@tauri-apps/api/core';

const cache = new Map<string, string>();
const MAX_CACHE_SIZE = 200;

function getCachedImageUrl(path: string): string | null {
    return cache.get(path) ?? null;
}

function setCachedImageUrl(path: string, url: string): void {
    if (cache.size >= MAX_CACHE_SIZE) {
        const firstKey = cache.keys().next().value;
        if (firstKey) {
            const old = cache.get(firstKey);
            if (old && old.startsWith('blob:')) URL.revokeObjectURL(old);
            cache.delete(firstKey);
        }
    }
    cache.set(path, url);
}

export function useImageSrc(path: string | undefined | null): string | null {
    if (!path) return null;
    if (path.startsWith('data:')) return path;

    const cached = getCachedImageUrl(path);
    if (cached) return cached;

    const src = convertFileSrc(path);
    setCachedImageUrl(path, src);
    return src;
}
