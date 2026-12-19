import { MigrationInterface, QueryRunner } from 'typeorm';

/**
 * User.mfaConfig and User.mfaSessions were declared on the entity without a
 * migration. MFA secrets inside mfaConfig are encrypted by MfaService, so the
 * column itself is plain jsonb.
 */
export class AddMfaColumnsToUsers1770900000000 implements MigrationInterface {
  name = 'AddMfaColumnsToUsers1770900000000';

  public async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`
      ALTER TABLE "users"
      ADD COLUMN IF NOT EXISTS "mfaConfig" jsonb DEFAULT NULL,
      ADD COLUMN IF NOT EXISTS "mfaSessions" jsonb DEFAULT NULL
    `);
  }

  public async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`
      ALTER TABLE "users"
      DROP COLUMN IF EXISTS "mfaSessions",
      DROP COLUMN IF EXISTS "mfaConfig"
    `);
  }
}
