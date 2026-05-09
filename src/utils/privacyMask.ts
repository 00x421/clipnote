const SENSITIVE_MASK = '...';
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const MIN_MASKED_CHARS = 4;

export interface MaskOptions {
  prefixVisible: number;
  suffixVisible: number;
  maskEmailDomain: boolean;
}

export const DEFAULT_MASK_OPTIONS: MaskOptions = {
  prefixVisible: 3,
  suffixVisible: 3,
  maskEmailDomain: false,
};

function maskMiddleChars(
  value: string,
  prefixVisible: number,
  suffixVisible: number,
): string {
  const chars = Array.from(value);
  if (chars.length <= MIN_MASKED_CHARS) {
    return SENSITIVE_MASK;
  }

  const available = chars.length - MIN_MASKED_CHARS;
  const totalRequested = prefixVisible + suffixVisible;
  let prefix: number;
  let suffix: number;

  if (totalRequested <= available) {
    prefix = prefixVisible;
    suffix = suffixVisible;
  } else {
    prefix =
      totalRequested > 0
        ? Math.floor((available * prefixVisible) / totalRequested)
        : 0;
    suffix = Math.min(suffixVisible, available - prefix);
  }

  return `${chars.slice(0, prefix).join('')}${SENSITIVE_MASK}${chars.slice(chars.length - suffix).join('')}`;
}

export function isSensitiveEntry(tags: string[]): boolean {
  return tags.some(
    (t) =>
      t.toLowerCase() === 'sensitive' ||
      t.toLowerCase() === '密码' ||
      t.toLowerCase() === 'password',
  );
}

export function formatSensitivePreview(
  content: string,
  contentType: string,
  options: MaskOptions = DEFAULT_MASK_OPTIONS,
): string {
  if (!content) return '';

  if (contentType === 'url') {
    try {
      const url = new URL(content);
      const protocol = url.protocol + '//';
      const rest = content.slice(protocol.length);
      return `${protocol}${maskMiddleChars(rest, options.prefixVisible, options.suffixVisible)}`;
    } catch {
      return maskMiddleChars(content, options.prefixVisible, options.suffixVisible);
    }
  }

  if (EMAIL_RE.test(content.trim())) {
    const email = content.trim();
    const atIndex = email.indexOf('@');
    const localPart = email.slice(0, atIndex);
    const domainPart = email.slice(atIndex + 1);

    const maskedLocal = maskMiddleChars(localPart, options.prefixVisible, 0);
    if (options.maskEmailDomain) {
      const maskedDomain = maskMiddleChars(
        domainPart,
        options.prefixVisible,
        options.suffixVisible,
      );
      return `${maskedLocal}@${maskedDomain}`;
    }
    return `${maskedLocal}@${domainPart}`;
  }

  return maskMiddleChars(content, options.prefixVisible, options.suffixVisible);
}
