import { MigrationInterface, QueryRunner } from 'typeorm';

export class AddMultisigPayoutNonce1770800000001 implements MigrationInterface {
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      `ALTER TABLE IF EXISTS "multisig_payouts" ADD COLUMN IF NOT EXISTS "nonce" varchar(64) NOT NULL DEFAULT ''`,
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "multisig_payouts" DROP COLUMN IF EXISTS "nonce"',
    );
  }
}
