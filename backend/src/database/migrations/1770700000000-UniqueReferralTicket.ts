import { MigrationInterface, QueryRunner } from 'typeorm';

export class UniqueReferralTicket1770700000000 implements MigrationInterface {
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      `CREATE UNIQUE INDEX IF NOT EXISTS "UQ_social_referrals_ticketId" ON "social_referrals" ("ticketId") WHERE "ticketId" IS NOT NULL`,
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`DROP INDEX IF EXISTS "UQ_social_referrals_ticketId"`);
  }
}
