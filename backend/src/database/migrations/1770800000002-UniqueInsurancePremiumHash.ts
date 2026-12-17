import { MigrationInterface, QueryRunner } from 'typeorm';

export class UniqueInsurancePremiumHash1770800000002
  implements MigrationInterface
{
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'CREATE UNIQUE INDEX IF NOT EXISTS "UQ_insurance_policies_premiumTransactionHash" ON "insurance_policies" ("premiumTransactionHash") WHERE "premiumTransactionHash" IS NOT NULL',
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'DROP INDEX IF EXISTS "UQ_insurance_policies_premiumTransactionHash"',
    );
  }
}
