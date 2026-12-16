import { IsEmail, IsOptional } from 'class-validator';

export class EmailTaxReceiptDto {
  @IsOptional()
  @IsEmail()
  to?: string;
}
