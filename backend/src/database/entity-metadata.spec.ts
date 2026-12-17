import 'reflect-metadata';
import * as path from 'path';
import { DataSource } from 'typeorm';

/**
 * A nullable string column without an explicit `type` reflects as Object and
 * stops the DataSource from loading. Fail here instead of at startup.
 */
describe('entity metadata', () => {
  it('builds for every entity', async () => {
    const source = new DataSource({
      type: 'postgres',
      entities: [path.join(__dirname, '..', '**', '*.entity.{ts,js}')],
    });
    // buildMetadatas is protected; it needs no database connection.
    await expect(
      (source as unknown as { buildMetadatas(): Promise<void> }).buildMetadatas(),
    ).resolves.toBeUndefined();
  });
});
