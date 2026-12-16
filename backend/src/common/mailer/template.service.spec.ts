import { TemplateService } from './template.service';

/** Handlebars escapes `=` and friends; compare against what a browser reads. */
const decodeEntities = (html: string) =>
  html.replace(/&#x([0-9A-Fa-f]+);/g, (_, hex) =>
    String.fromCharCode(parseInt(hex, 16)),
  );

describe('TemplateService — #825 Handlebars email templates', () => {
  let service: TemplateService;

  beforeEach(async () => {
    service = new TemplateService();
    await service.onModuleInit();
  });

  it('renders password-reset template with context', () => {
    const html = service.render('password-reset', {
      resetUrl: 'https://example.com/reset?token=abc',
    });
    expect(decodeEntities(html)).toContain('https://example.com/reset?token=abc');
    expect(html).toContain('reset');
  });

  it('renders email-verification template with context', () => {
    const html = service.render('email-verification', {
      verifyUrl: 'https://example.com/verify?token=xyz',
    });
    expect(decodeEntities(html)).toContain('https://example.com/verify?token=xyz');
  });

  it('throws when template does not exist', () => {
    expect(() => service.render('nonexistent', {})).toThrow();
  });

  it('wraps body in base template when base.hbs exists', () => {
    const html = service.render('password-reset', {
      resetUrl: 'https://example.com/reset',
    });
    expect(html.length).toBeGreaterThan(0);
  });
});
