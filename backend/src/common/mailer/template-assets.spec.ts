import * as fs from 'fs';
import * as path from 'path';

describe('email template assets', () => {
  it('are copied into the build by nest-cli', () => {
    const config = JSON.parse(
      fs.readFileSync(path.join(__dirname, '../../../nest-cli.json'), 'utf8'),
    );
    expect(config.compilerOptions.assets).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ include: 'common/mailer/templates/*.hbs' }),
      ]),
    );
    expect(fs.readdirSync(path.join(__dirname, 'templates'))).toContain('base.hbs');
  });
});
