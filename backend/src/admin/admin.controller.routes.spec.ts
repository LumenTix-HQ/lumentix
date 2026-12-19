import 'reflect-metadata';
import { RequestMethod } from '@nestjs/common';
import { METHOD_METADATA, PATH_METADATA } from '@nestjs/common/constants';
import { AdminController } from './admin.controller';

/**
 * Nest registers a controller's routes in the order its methods are declared,
 * and the first matching route wins. `GET admin/users/search` must therefore
 * be declared before `GET admin/users/:id`, or a search request is routed to
 * the user lookup and rejected by its UUID pipe (Issue #1853).
 */
describe('AdminController route order', () => {
  const getRoutes = (): string[] =>
    Object.getOwnPropertyNames(AdminController.prototype)
      .map((name) => {
        const handler = (AdminController.prototype as unknown as Record<string, unknown>)[name];
        if (typeof handler !== 'function') return null;
        if (Reflect.getMetadata(METHOD_METADATA, handler) !== RequestMethod.GET) return null;
        return Reflect.getMetadata(PATH_METADATA, handler) as string | undefined;
      })
      .filter((path): path is string => typeof path === 'string');

  it('declares GET users/search before GET users/:id', () => {
    const routes = getRoutes();

    expect(routes).toContain('users/search');
    expect(routes).toContain('users/:id');
    expect(routes.indexOf('users/search')).toBeLessThan(routes.indexOf('users/:id'));
  });
});
